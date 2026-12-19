#![windows_subsystem = "windows"]
mod backend;
mod ui;

#[link(name = "kernel32")]
extern "system" {
    fn AttachConsole(process_id: u32) -> i32;
}
#[link(name = "user32")]
extern "system" {
    fn MessageBoxW(hwnd: isize, text: *const u16, caption: *const u16, flags: u32) -> i32;
}

fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if !args.is_empty() {
        unsafe { AttachConsole(u32::MAX); }
    }
    let result = match args.as_slice() {
        [] => ui::run(),
        [arg] if arg == "--check" => backend::check().map(|text| println!("{text}")),
        [arg] if arg == "--roster" => backend::roster().map(|entries| {
            for item in entries { println!("{:02}	{}	{}", item.id, item.name, item.state); }
        }),
        [arg] if arg == "--self-test" => backend::self_test().map(|text| println!("{text}")),
        _ => Err("Usage: codex-more.exe [--check | --roster | --self-test]".into()),
    };
    if let Err(err) = result {
        if args.is_empty() {
            let text: Vec<u16> = err.encode_utf16().chain(Some(0)).collect();
            let caption: Vec<u16> = "Codex More".encode_utf16().chain(Some(0)).collect();
            unsafe { MessageBoxW(0, text.as_ptr(), caption.as_ptr(), 0x10); }
        } else {
            eprintln!("{err}");
        }
        std::process::exit(1);
    }
}