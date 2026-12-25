use std::time::Duration;

use coding_assistant_dependencies::ExternalTool as _;
use coding_assistant_repl::PythonRuntime;

use crate::tools::spec::ToolContext;

const NO_INTERPRETER: &str = "no Python interpreter found on PATH (tried python3, python, py -3). \
                              Install Python 3 and restart coding-assistant.";

pub(crate) async fn spawn_kernel(
    tool_context: &ToolContext,
    context: Option<&str>,
    round_timeout: Option<Duration>,
) -> Result<PythonRuntime, String> {
    let interpreter = coding_assistant_dependencies::Python::resolve().ok_or(NO_INTERPRETER)?;
    let (program, fixed_args) = coding_assistant_dependencies::split_interpreter_spec(&interpreter);
    PythonRuntime::spawn(context, round_timeout, |kernel_args| {
        let mut args = fixed_args;
        args.extend(kernel_args);
        crate::tools::shell::sandboxed_runner_command(
            tool_context,
            &program,
            args,
            &tool_context.workspace,
            coding_assistant_repl::INLINE_ROUND_TIMEOUT,
        )
        .map_err(|error| error.to_string())
    })
    .await
}
