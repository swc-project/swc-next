#[path = "../support/mod.rs"]
mod support;

fn main() -> Result<(), String> {
    support::run("input.jsx")
}
