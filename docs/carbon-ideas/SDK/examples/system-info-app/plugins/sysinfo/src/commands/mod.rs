use carbon_plugin::Context;

use crate::Result;

pub mod panel;
mod sample_cpu;
mod watch_processes;
mod whoami;

pub use sample_cpu::sample_cpu;
pub use watch_processes::watch_processes;
pub use whoami::whoami;

pub fn register(cx: &mut Context) -> Result<()> {
    cx.register(sample_cpu)?;
    cx.register(watch_processes)?;
    cx.register(whoami)?;
    Ok(())
}
