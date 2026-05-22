/// Metric name constants — use these everywhere instead of string literals
/// to ensure consistency across the codebase.
pub mod names {
    pub const INTENT_TOTAL: &str = "stretch.intent.total";
    pub const INTENT_LATENCY_MS: &str = "stretch.intent.latency_ms";
    pub const TOOL_CALL_TOTAL: &str = "stretch.tool.call.total";
    pub const TOOL_CALL_ERROR_TOTAL: &str = "stretch.tool.call.error.total";
    pub const POLICY_DENY_TOTAL: &str = "stretch.policy.deny.total";
    pub const UPSTREAM_ATTACH_TOTAL: &str = "stretch.mcp.upstream.attach.total";
    pub const LLM_INPUT_TOKENS: &str = "stretch.llm.input_tokens";
    pub const LLM_OUTPUT_TOKENS: &str = "stretch.llm.output_tokens";
    pub const LLM_CACHE_HIT_TOKENS: &str = "stretch.llm.cache_hit_tokens";
}
