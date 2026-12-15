mod brew;
mod menu;

fn main() {
    menu::run(std::env::args().any(|arg| arg == "--verify"));
}
