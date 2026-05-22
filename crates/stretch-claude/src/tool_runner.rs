use crate::{
    client::{ClaudeClient, MessageOptions, Response},
    error::{Error, Result},
    models::Message,
};
use async_trait::async_trait;
use serde_json::Value;
use tracing::{debug, instrument};

const DEFAULT_MAX_ITERATIONS: u32 = 10;

/// A tool that the Claude tool runner can call.
#[async_trait]
pub trait ClaudeTool: Send + Sync {
    fn name(&self) -> &str;
    fn description(&self) -> &str;
    fn input_schema(&self) -> Value;
    async fn call(&self, input: Value) -> Value;
}

/// Runs the Claude tool-use loop until stop_reason == "end_turn" or the iteration cap.
///
/// Use this instead of writing the loop manually. The runner:
/// 1. Sends the initial request
/// 2. On `tool_use` stop reason, executes tools, appends results, loops
/// 3. Returns the final Response when Claude stops calling tools
pub struct ToolRunner<'a> {
    client: &'a ClaudeClient,
    tools: Vec<Box<dyn ClaudeTool>>,
    max_iterations: u32,
}

impl<'a> ToolRunner<'a> {
    pub fn new(client: &'a ClaudeClient, tools: Vec<Box<dyn ClaudeTool>>) -> Self {
        Self {
            client,
            tools,
            max_iterations: DEFAULT_MAX_ITERATIONS,
        }
    }

    pub fn with_max_iterations(mut self, n: u32) -> Self {
        self.max_iterations = n;
        self
    }

    #[instrument(skip(self, messages, opts), fields(max_iter = self.max_iterations))]
    pub async fn run(
        &self,
        mut messages: Vec<Message>,
        opts: MessageOptions,
    ) -> Result<Response> {
        let tools_schema = self.build_tools_schema();
        let opts = opts.with_tools(tools_schema);

        for iteration in 0..self.max_iterations {
            debug!(iteration, "tool runner iteration");
            let response = self.client.message(messages.clone(), MessageOptions {
                system: opts.system.clone(),
                max_tokens: opts.max_tokens,
                tools: opts.tools.clone(),
                effort: opts.effort,
                task_budget_tokens: opts.task_budget_tokens,
            }).await?;

            if !response.has_tool_use() {
                return Ok(response);
            }

            // Append Claude's turn to messages
            messages.push(Message {
                role: crate::models::Role::Assistant,
                content: crate::models::MessageContent::Blocks(
                    response.content.iter().filter_map(|c| {
                        match c {
                            crate::client::ContentItem::Text { text } => {
                                Some(crate::models::ContentBlock::Text { text: text.clone() })
                            }
                            crate::client::ContentItem::ToolUse(b) => {
                                Some(crate::models::ContentBlock::ToolUse {
                                    id: b.id.clone(),
                                    name: b.name.clone(),
                                    input: b.input.clone(),
                                })
                            }
                            _ => None,
                        }
                    }).collect()
                ),
            });

            // Execute all tool calls in parallel
            let tool_results = self.execute_tools(&response).await;

            // Append tool results as a user turn
            let result_blocks: Vec<crate::models::ContentBlock> = tool_results
                .into_iter()
                .map(|(id, result)| crate::models::ContentBlock::ToolResult {
                    tool_use_id: id,
                    content: serde_json::to_string(&result).unwrap_or_default(),
                })
                .collect();

            messages.push(Message {
                role: crate::models::Role::User,
                content: crate::models::MessageContent::Blocks(result_blocks),
            });

        }

        Err(Error::LoopLimitExceeded {
            limit: self.max_iterations,
        })
    }

    async fn execute_tools(
        &self,
        response: &Response,
    ) -> Vec<(String, Value)> {
        let mut handles = Vec::new();

        for tool_use in response.tool_uses() {
            let tool = self
                .tools
                .iter()
                .find(|t| t.name() == tool_use.name);

            if let Some(tool) = tool {
                let id = tool_use.id.clone();
                let input = tool_use.input.clone();
                let result = tool.call(input).await;
                handles.push((id, result));
            } else {
                handles.push((
                    tool_use.id.clone(),
                    serde_json::json!({ "error": format!("unknown tool: {}", tool_use.name) }),
                ));
            }
        }

        handles
    }

    fn build_tools_schema(&self) -> Value {
        Value::Array(
            self.tools
                .iter()
                .map(|t| {
                    serde_json::json!({
                        "name": t.name(),
                        "description": t.description(),
                        "input_schema": t.input_schema(),
                    })
                })
                .collect(),
        )
    }
}
