//! Build script staging the self-contained Windows App SDK runtime and
//! embedding the reg-free WinRT activation manifest into the executable.

fn main() {
    windows_reactor_setup::as_self_contained();
}
