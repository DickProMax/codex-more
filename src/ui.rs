use std::ffi::c_void;
use std::ptr::{null, null_mut};

type Handle = *mut c_void;
const TRAY_MESSAGE:u32=0x8007;
#[repr(C)]
struct TrayData {
    size:u32, hwnd:Handle, id:u32, flags:u32, callback:u32, icon:Handle,
    tip:[u16;128], state:u32, state_mask:u32, info:[u16;256], version:u32,
    info_title:[u16;64], info_flags:u32, guid:[u32;4], balloon_icon:Handle,
}
#[link(name="shell32")]
extern "system" { fn Shell_NotifyIconW(message:u32,data:*mut TrayData)->i32; }
#[repr(C)]
struct Point { x:i32,y:i32 }
static mut TRAY_ADDED:bool=false;
static mut TASKBAR_CREATED:u32=0;

unsafe fn manager_icon(small:bool)->Handle {
    // Resource 101 resides in this independent manager, not the official app.
    let (x,y)=if small {(49,50)} else {(11,12)};
    let icon=LoadImageW(GetModuleHandleW(null()),101usize as *const u16,1,GetSystemMetrics(x),GetSystemMetrics(y),0x8000);
    if icon.is_null() {LoadIconW(null_mut(),32512usize as *const u16)} else {icon}
}
unsafe fn tray(hwnd:Handle, add:bool)->bool {
    let mut d:TrayData=std::mem::zeroed();
    d.size=std::mem::size_of::<TrayData>() as u32;
    d.hwnd=hwnd; d.id=1;
    if add {
        d.flags=7; d.callback=TRAY_MESSAGE;
        d.icon=manager_icon(true);
        let tip=wide("Codex More");
        d.tip[..tip.len()].copy_from_slice(&tip);
    }
    Shell_NotifyIconW(if add {0} else {2},&mut d)!=0
}
unsafe fn restore_manager(hwnd:Handle) {
    // Restore before deleting the icon so a shell failure cannot strand the window.
    ShowWindow(hwnd,9);
    SetForegroundWindow(hwnd);
    if TRAY_ADDED { let _=tray(hwnd,false); TRAY_ADDED=false; }
}
#[repr(C)]
struct Rect { left:i32, top:i32, right:i32, bottom:i32 }
#[repr(C)]
struct OwnerDraw { kind:u32, id:u32, item:u32, action:u32, state:u32, wnd:Handle, dc:Handle, rect:Rect, data:usize }
const SHELL:u32 = 0x00FAF8F7;
const RAIL:u32 = 0x00F8F3F1;
const INK:u32 = 0x0029231F;
const ACCENT:u32 = 0x00D26719;
type Proc = unsafe extern "system" fn(Handle, u32, usize, isize) -> isize;
#[repr(C)]
struct Class {
    style: u32, wndproc: Option<Proc>, cls_extra: i32, wnd_extra: i32,
    instance: Handle, icon: Handle, cursor: Handle, background: Handle,
    menu: *const u16, name: *const u16,
}
#[repr(C)]
struct Message {
    hwnd: Handle, msg: u32, w: usize, l: isize, time: u32, x: i32, y: i32, private: u32,
}
#[link(name = "user32")]
extern "system" {
    fn LoadIconW(inst:Handle,name:*const u16)->Handle;
    fn RegisterWindowMessageW(value:*const u16)->u32;
    fn SetForegroundWindow(hwnd:Handle)->i32;
    fn CreatePopupMenu()->Handle;
    fn AppendMenuW(menu:Handle,flags:u32,id:usize,text:*const u16)->i32;
    fn TrackPopupMenu(menu:Handle,flags:u32,x:i32,y:i32,reserved:i32,wnd:Handle,rect:*const Rect)->i32;
    fn DestroyMenu(menu:Handle)->i32;
    fn GetCursorPos(point:*mut Point)->i32;
    fn PostMessageW(hwnd:Handle,msg:u32,w:usize,l:isize)->i32;
    fn GetWindowTextW(wnd:Handle, buffer:*mut u16, size:i32)->i32;
    fn DrawTextW(dc:Handle,text:*const u16,len:i32,r:*mut Rect,format:u32)->i32;
    fn DrawFocusRect(dc:Handle,r:*const Rect)->i32;
    fn FillRect(dc:Handle,r:*const Rect,brush:Handle)->i32;
    fn GetParent(wnd:Handle)->Handle;
    fn LoadImageW(inst:Handle,name:*const u16,kind:u32,w:i32,h:i32,flags:u32)->Handle;
    fn GetSystemMetrics(index:i32)->i32;
    fn SetTimer(wnd:Handle,id:usize,millis:u32,cb:Handle)->usize;
    fn KillTimer(wnd:Handle,id:usize)->i32;
    fn GetKeyState(key:i32)->i16;
    fn SetCapture(wnd:Handle)->Handle;
    fn ReleaseCapture()->i32;
    fn GetWindowRect(wnd:Handle,r:*mut Rect)->i32;
    fn SetFocus(wnd:Handle)->Handle;
    fn IsWindowVisible(wnd:Handle)->i32;
    fn InvalidateRect(wnd:Handle,rect:*const Rect,erase:i32)->i32;

    fn RegisterClassW(c: *const Class) -> u16;
    fn CreateWindowExW(ex: u32, class: *const u16, text: *const u16, style: u32,
        x: i32, y: i32, w: i32, h: i32, parent: Handle, menu: Handle, hinst: Handle, param: Handle) -> Handle;
    fn DefWindowProcW(hwnd: Handle, msg: u32, w: usize, l: isize) -> isize;
    fn ShowWindow(hwnd: Handle, cmd: i32) -> i32;
    fn GetMessageW(msg: *mut Message, wnd: Handle, low: u32, high: u32) -> i32;
    fn TranslateMessage(msg: *const Message) -> i32;
    fn DispatchMessageW(msg: *const Message) -> isize;
    fn PostQuitMessage(code: i32);
    fn LoadCursorW(inst: Handle, name: *const u16) -> Handle;
    fn SendMessageW(hwnd: Handle, msg: u32, w: usize, l: isize) -> isize;
    fn SetWindowTextW(hwnd: Handle, text: *const u16) -> i32;
    fn GetDlgItem(hwnd: Handle, id: i32) -> Handle;
    fn IsDialogMessageW(hwnd: Handle, msg: *mut Message) -> i32;
}
#[link(name = "kernel32")]
extern "system" { fn GetModuleHandleW(name: *const u16) -> Handle; fn MoveFileExW(from: *const u16, to: *const u16, flags: u32) -> i32; }
#[link(name = "gdi32")]
extern "system" {
    fn GetStockObject(index: i32) -> Handle;
    fn CreateFontW(h:i32,w:i32,esc:i32,orient:i32,weight:i32,italic:u32,under:u32,strike:u32,charset:u32,out:u32,clip:u32,quality:u32,pitch:u32,face:*const u16)->Handle;
    fn CreateSolidBrush(color:u32)->Handle;
    fn CreatePen(style:i32,width:i32,color:u32)->Handle;
    fn SelectObject(dc:Handle,obj:Handle)->Handle;
    fn DeleteObject(obj:Handle)->i32;
    fn RoundRect(dc:Handle,l:i32,t:i32,r:i32,b:i32,w:i32,h:i32)->i32;
    fn SetTextColor(dc:Handle,value:u32)->u32;
    fn SetBkMode(dc:Handle,mode:i32)->i32;
}
unsafe fn box_fill(dc:Handle,r:&Rect,color:u32) {
    let b=CreateSolidBrush(color);
    FillRect(dc,r,b);
    DeleteObject(b);
}
unsafe fn pill(dc:Handle,r:&Rect,fill:u32,outline:u32) {
    let b=CreateSolidBrush(fill);
    let p=CreatePen(0,1,outline);
    let ob=SelectObject(dc,b);
    let op=SelectObject(dc,p);
    RoundRect(dc,r.left,r.top,r.right,r.bottom,13,13);
    SelectObject(dc,ob); SelectObject(dc,op); DeleteObject(b); DeleteObject(p);
}
unsafe fn draw_button(d:&OwnerDraw) {
    let accent=[NEW,CLEAR].contains(&(d.id as i32));
    let nav=[MANAGE,SETTINGS].contains(&(d.id as i32));
    let settings=IsWindowVisible(GetDlgItem(GetParent(d.wnd),DEFAULT_PICK)) != 0;
    let selected=(d.id as i32==MANAGE&&!settings)||(d.id as i32==SETTINGS&&settings);
    let fill=match (accent,nav,d.state & 1 != 0) {
        (true,_,true)=>0x00B95A16,
        (true,_,false)=>ACCENT,
        (_,true,true)=>0x00F8EEE8,
        (_,true,false) if selected=>0x00FAEFE6,
        (_,true,false)=>RAIL,
        (_,false,true)=>0x00F8EEE8,
        _=>0x00FFFFFF
    };
    box_fill(d.dc,&d.rect,if nav {RAIL} else {SHELL});
    pill(d.dc,&d.rect,fill,if accent||nav {fill} else {0x00E7E2DC});
    if selected { pill(d.dc,&Rect{left:d.rect.left+3,top:d.rect.top+11,right:d.rect.left+7,bottom:d.rect.bottom-11},ACCENT,ACCENT); }
    let mut buf=[0u16;128];
    let len=GetWindowTextW(d.wnd,buf.as_mut_ptr(),128);
    let mut r=Rect {left:d.rect.left+8,top:d.rect.top+1,right:d.rect.right-8,bottom:d.rect.bottom-1};
    SendMessageW(d.wnd,0x0031,0,0).try_into().ok().map(|font:usize| SelectObject(d.dc,font as Handle));
    SetBkMode(d.dc,1); SetTextColor(d.dc,if accent {0x00FFFFFF}else{INK});
    DrawTextW(d.dc,buf.as_ptr(),len,&mut r,0x825);
    if d.state & 0x10 != 0 { DrawFocusRect(d.dc,&r); }
}


const MANAGE: i32 = 201;
const SETTINGS: i32 = 202;
const INTRO: i32 = 203;
const ROW_BASE:i32=310;
const NEW:i32=220;
const EDIT_NAME:i32=221;
const RENAME:i32=222;
const COLUMNS:i32=223;
const FILTER:i32=225;
const BULK:i32=226;
static mut MULTI:u16=0;
static mut DRAG:u8=0;
static mut DROP:u8=0;

unsafe fn hit_card(l:isize) -> u8 {
    let x=(l as i16) as i32;
    let y=((l>>16) as i16) as i32;
    for i in 0..8usize {
        let left=211+283*(i as i32%2);
        let top=132+93*(i as i32/2);
        if x>=left && x<left+273 && y>=top && y<top+86 { return ROW_IDS[i]; }
    }
    0
}

unsafe fn visible_mask()->u16 {
    let mut mask=0;
    for i in 0..8 {let id=ROW_IDS[i]; if (2..=8).contains(&id) {mask |= 1u16<<id;} }
    mask
}

unsafe fn choose_many(hwnd:Handle,id:u8) {
    if id<2 { MULTI=0; return; }
    if GetKeyState(0x10)<0 && SELECTED>1 {
        let mut first=None;
        let mut last=None;
        for i in 0..8 {
            if ROW_IDS[i]==SELECTED {first=Some(i);}
            if ROW_IDS[i]==id {last=Some(i);}
        }
        MULTI=1<<id;
        if let (Some(a),Some(b))=(first,last) {
            for i in a.min(b)..=a.max(b) {let n=ROW_IDS[i]; if n>1 {MULTI|=1<<n;}}
        }
    } else if GetKeyState(0x11)<0 {
        MULTI ^= 1<<id;
    } else { MULTI=1<<id; }
    let count=MULTI.count_ones();
    say(hwnd,&format!("已选 {count} 个独立实例 · Ctrl 多选 / Shift 连选 · 拖卡片左缘可排序"));
}

unsafe fn can_drag(hwnd:Handle)->bool {
    if IsWindowVisible(GetDlgItem(hwnd,COLUMNS))==0 {return false;}
    !COMMITTED_FILTER
}
const SELECTION:i32=224;
static mut SELECTED:u8=2;
static mut RENAME_TARGET:u8=0;
static mut ROW_IDS:[u8;8]=[0;8];

unsafe fn close_rename(hwnd:Handle) {
    RENAME_TARGET=0;
    for id in [EDIT_NAME,RENAME] { ShowWindow(GetDlgItem(hwnd,id),0); }
}
unsafe fn card_menu(hwnd:Handle, button:Handle, slot:u8, name:&str) {
    let menu=CreatePopupMenu();
    if menu.is_null() { return; }
    AppendMenuW(menu,0,11,wide("重命名").as_ptr());
    AppendMenuW(menu,0,12,wide("打开并前往官方登录").as_ptr());
    let mut r=Rect{left:0,top:0,right:0,bottom:0};
    let command=if GetWindowRect(button,&mut r)!=0 {
        TrackPopupMenu(menu,0x0182,r.left,r.bottom,0,hwnd,null())
    } else {0};
    DestroyMenu(menu);
    match command {
        11=>{
            RENAME_TARGET=slot;
            let edit=GetDlgItem(hwnd,EDIT_NAME);
            SetWindowTextW(edit,wide(name).as_ptr());
            ShowWindow(edit,5); ShowWindow(GetDlgItem(hwnd,RENAME),5);
            SetFocus(edit); SendMessageW(edit,0x00B1,0,-1);
        }
        12=>{
            close_rename(hwnd);
            match crate::backend::open(slot) {
                Ok(s)=>say(hwnd,&format!("实例 {slot:02}：{s}\r\n请在该官方窗口手动登录；若回到原版，请停止。")),
                Err(e)=>say(hwnd,&format!("实例 {slot:02} 未打开：{e}")),
            }
        }
        _=>{}
    }
}
unsafe fn say(hwnd:Handle,s:&str) { SetWindowTextW(GetDlgItem(hwnd,STATUS),wide(s).as_ptr()); }
unsafe fn selection(hwnd:Handle,id:u8,name:&str) {
    SELECTED=id;
    InvalidateRect(hwnd,null(),1);
    SetWindowTextW(GetDlgItem(hwnd,SELECTION),wide(&format!("已选：{id:02} · {name}")).as_ptr());
}
const ROSTER_TIMER:usize=80;
type Roster=Result<Vec<crate::backend::Entry>,String>;
static CACHE:std::sync::Mutex<Vec<crate::backend::Entry>>=std::sync::Mutex::new(Vec::new());
static WORKER:std::sync::Mutex<Option<std::sync::mpsc::Receiver<Roster>>>=std::sync::Mutex::new(None);
static mut REFRESH_AGAIN:bool=false;
static mut COMMITTED_FILTER:bool=false;

unsafe fn start_roster(hwnd:Handle, queue:bool) {
    let mut worker=WORKER.lock().unwrap_or_else(|e|e.into_inner());
    if worker.is_some() { if queue {REFRESH_AGAIN=true;} return; }
    if SetTimer(hwnd,ROSTER_TIMER,100,null_mut())==0 {
        say(hwnd,"无法安排状态刷新。仍显示上次已知实例。");
        return;
    }
    let (tx,rx)=std::sync::mpsc::channel();
    match std::thread::Builder::new().name("codex-more-roster".into()).spawn(move || {
        let roster=std::panic::catch_unwind(crate::backend::roster)
            .unwrap_or_else(|_| Err("无法读取运行状态".into()));
        let _=tx.send(roster);
    }) {
        Ok(_) => { *worker=Some(rx); say(hwnd,"正在后台更新状态，不影响切换页面。"); }
        Err(_) => { KillTimer(hwnd,ROSTER_TIMER); say(hwnd,"无法启动状态刷新，仍显示上次已知实例。"); }
    }
}
unsafe fn poll_roster(hwnd:Handle) {
    use std::sync::mpsc::TryRecvError;
    let complete={
        let mut worker=WORKER.lock().unwrap_or_else(|e|e.into_inner());
        let Some(rx)=worker.as_ref() else {KillTimer(hwnd,ROSTER_TIMER);return;};
        let result=match rx.try_recv() {
            Ok(r)=>r,
            Err(TryRecvError::Empty)=>return,
            Err(TryRecvError::Disconnected)=>Err("状态读取已中断".into()),
        };
        worker.take();
        result
    };
    KillTimer(hwnd,ROSTER_TIMER);
    if let Ok(entries)=complete {
        *CACHE.lock().unwrap_or_else(|e|e.into_inner())=entries;
        if IsWindowVisible(GetDlgItem(hwnd,COLUMNS))!=0 {refresh(hwnd);}
    } else if let Err(e)=complete {
        say(hwnd,&format!("状态更新失败，保留上次已知实例：{e}"));
    }
    if REFRESH_AGAIN {REFRESH_AGAIN=false;start_roster(hwnd,false);}
}
unsafe fn refresh(hwnd:Handle) {
    for i in 0..8 {
        ROW_IDS[i]=0;
        for j in 0..4 { ShowWindow(GetDlgItem(hwnd,ROW_BASE+4*i as i32+j),0); }
    }
    let cache=CACHE.lock().unwrap_or_else(|e|e.into_inner());
    let fallback=[crate::backend::Entry{id:1,name:"原版 Codex".into(),state:"尚未读取".into()}];
    let entries=if cache.is_empty(){&fallback[..]}else{&cache[..]};
    {
        {
            let mut query=[0u16;128];
            let size=GetWindowTextW(GetDlgItem(hwnd,FILTER),query.as_mut_ptr(),128).max(0) as usize;
            let query=String::from_utf16_lossy(&query[..size]).trim().to_lowercase();
            COMMITTED_FILTER=!query.is_empty();
            let visible=entries.iter().filter(|e| query.is_empty() ||
                format!("{:02} {} {}",e.id,e.name,e.state).to_lowercase().contains(&query));
            for (i,e) in visible.take(8).enumerate() {
                let id=ROW_BASE+4*i as i32;
                ROW_IDS[i]=e.id;
                SetWindowTextW(GetDlgItem(hwnd,id),wide(&format!("{:02}  {}",e.id,e.name)).as_ptr());
                SetWindowTextW(GetDlgItem(hwnd,id+1),wide(&e.state).as_ptr());
                for j in 0..if e.id==1 {2} else {4} { ShowWindow(GetDlgItem(hwnd,id+j),5); }
                if e.id==SELECTED { selection(hwnd,e.id,&e.name); }
            }
            say(hwnd,if ROW_IDS[0]==0 {"没有匹配的实例。清空搜索后再刷新。"} else {"登录请在对应官方窗口内手动完成；若回到原窗口，请停止。"});
        }

    }
}
const BRAND: i32 = 212;
static mut UI_FONT:Handle = null_mut();
static mut HEADING_FONT:Handle = null_mut();



const SETTINGS_TITLE: i32 = 207;
const SETTINGS_BODY: i32 = 208;
const CLEAR: i32 = 209;
const MAIN_CTRLS: [i32;7] = [NEW,COLUMNS,SELECTION,REFRESH,STATUS,FILTER,BULK];
const DEFAULT_PICK: i32 = 210;
const SETTINGS_RESULT: i32 = 211;
const SETTINGS_CTRLS: [i32;5] = [SETTINGS_TITLE,SETTINGS_BODY,CLEAR,DEFAULT_PICK,SETTINGS_RESULT];

fn preference_path() -> std::io::Result<std::path::PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from)
        .filter(|p| p.is_absolute() && matches!(p.components().next(), Some(std::path::Component::Prefix(prefix)) if matches!(prefix.kind(),std::path::Prefix::Disk(_))))
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput,"LOCALAPPDATA 路径不可用"))?;
    let path = base.join("CodexMoreManager").join("default-slot.txt");
    use std::os::windows::fs::MetadataExt;
    for p in path.ancestors() {
        match std::fs::symlink_metadata(p) {
            Ok(m) if m.file_attributes() & 0x400 != 0 => return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput,"设置路径包含重解析点")),
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(path)
}

fn parse_slot(bytes: &[u8]) -> Option<u8> {
    let value = *bytes.first()?;
    if matches!(value,b'2'..=b'8') && matches!(&bytes[1..], b"" | b"\n" | b"\r\n") { Some(value - b'0') } else { None }
}

fn load_default() -> u8 {
    use std::io::Read;
    let mut bytes = Vec::new();
    if let Ok(file) = preference_path().and_then(std::fs::File::open) {
        if file.take(4).read_to_end(&mut bytes).is_ok() { return parse_slot(&bytes).unwrap_or(2); }
    }
    2
}

fn save_default(slot: u8) -> std::io::Result<()> {
    use std::{io::Write, os::windows::ffi::OsStrExt};
    assert!((2..=8).contains(&slot));
    let file = preference_path()?;
    std::fs::create_dir_all(file.parent().unwrap())?;
    let file = preference_path()?;
    let tmp = file.with_extension(format!("{}.{}.tmp",std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()));
    let mut handle = std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
    let result = handle.write_all(&[b'0'+slot,b'\n']).and_then(|_| handle.sync_all());
    drop(handle);
    let result = result.and_then(|_| {
        let from: Vec<_> = tmp.as_os_str().encode_wide().chain(Some(0)).collect();
        let to: Vec<_> = file.as_os_str().encode_wide().chain(Some(0)).collect();
        if unsafe { MoveFileExW(from.as_ptr(),to.as_ptr(),1|8) } == 0 { Err(std::io::Error::last_os_error()) } else { Ok(()) }
    });
    if result.is_err() { let _ = std::fs::remove_file(&tmp); }
    result
}

#[cfg(test)]
mod tests {
    use super::parse_slot;
    #[test]
    fn parses_only_supported_slots() {
        assert_eq!(parse_slot(b"2\n"),Some(2));
        assert_eq!(parse_slot(b"8\r\n"),Some(8));
        for input in [&b""[..], &b"1"[..], &b"9"[..], &b"25"[..], &b"2\nX"[..], &b" 3"[..]] { assert_eq!(parse_slot(input),None); }
    }
}

unsafe fn show_page(hwnd: Handle, settings: bool) {
    close_rename(hwnd);
    for id in MAIN_CTRLS { ShowWindow(GetDlgItem(hwnd,id), if settings {0} else {5}); }
    if settings {
        for i in 0..32 { ShowWindow(GetDlgItem(hwnd,ROW_BASE+i),0); }
    } else { refresh(hwnd); }
    for id in SETTINGS_CTRLS { ShowWindow(GetDlgItem(hwnd,id), if settings {5} else {0}); }
    SetWindowTextW(GetDlgItem(hwnd,INTRO),wide(if settings {"设置"} else {"实例管理"}).as_ptr());
    for id in [MANAGE,SETTINGS] { InvalidateRect(GetDlgItem(hwnd,id),null(),0); }
    InvalidateRect(hwnd,null(),1);
}
const REFRESH: i32 = 102;


const STATUS: i32 = 105;
fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }

unsafe fn control(parent: Handle, class: &str, label: &str, id: i32, flags: u32, x: i32, y: i32, w: i32, h: i32) -> Handle {
    let wnd = CreateWindowExW(0, wide(class).as_ptr(), wide(label).as_ptr(), 0x50000000 | flags,
        x, y, w, h, parent, id as usize as Handle, GetModuleHandleW(null()), null_mut());
    if !wnd.is_null() {
        let font=if [INTRO,BRAND].contains(&id) { HEADING_FONT } else { UI_FONT };
        SendMessageW(wnd,0x0030,if font.is_null() {GetStockObject(17)} else {font} as usize,1);
    }
    wnd
}

unsafe extern "system" fn event(hwnd: Handle, msg: u32, w: usize, l: isize) -> isize {
    if TASKBAR_CREATED!=0 && msg==TASKBAR_CREATED && TRAY_ADDED {
        TRAY_ADDED=tray(hwnd,true);
        if !TRAY_ADDED { restore_manager(hwnd); }
        return 0;
    }
    match msg {
        0x0112 if w & 0xfff0 == 0xf020 => {
            if !TRAY_ADDED { TRAY_ADDED=tray(hwnd,true); }
            if TRAY_ADDED { ShowWindow(hwnd,0); 0 } else { DefWindowProcW(hwnd,msg,w,l) }
        }
        TRAY_MESSAGE if w==1 => {
            match l as u32 {
                0x0202 | 0x0203 | 0x0400 | 0x0401 => restore_manager(hwnd),
                0x0205 | 0x007b => {
                    let menu=CreatePopupMenu();
                    let mut pt=Point{x:0,y:0};
                    if !menu.is_null() {
                        AppendMenuW(menu,0,1,wide("打开 Codex More").as_ptr());
                        AppendMenuW(menu,0,2,wide("退出 Codex More").as_ptr());
                        if GetCursorPos(&mut pt)!=0 {
                            SetForegroundWindow(hwnd);
                            match TrackPopupMenu(menu,0x0182,pt.x,pt.y,0,hwnd,null()) {
                                1 => restore_manager(hwnd),
                                2 => { PostMessageW(hwnd,0x0010,0,0); }
                                _ => {}
                            }
                            PostMessageW(hwnd,0,0,0);
                        }
                        DestroyMenu(menu);
                    }
                }
                _=>{}
            }
            0
        }
        1 => {
            TASKBAR_CREATED=RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
            let fontname=wide("Segoe UI Variable");
            UI_FONT=CreateFontW(-15,0,0,0,400,0,0,0,1,0,0,5,0,fontname.as_ptr());
            HEADING_FONT=CreateFontW(-24,0,0,0,600,0,0,0,1,0,0,5,0,fontname.as_ptr());
            let mut controls = vec![
                control(hwnd,"BUTTON","实例管理",MANAGE,0x0001000B,17,90,144,38),
                control(hwnd,"BUTTON","设置",SETTINGS,0x0001000B,17,138,144,38),
                control(hwnd,"STATIC","Codex More",BRAND,0,22,26,145,34),
                control(hwnd,"STATIC","实例管理",INTRO,0,208,58,486,34),
                control(hwnd,"BUTTON","+ 新建实例",NEW,0x0001000B,604,55,148,36),
                control(hwnd,"BUTTON","搜索 / 刷新",REFRESH,0x0001000B,490,55,109,36),
                control(hwnd,"STATIC","实例库  ·  按编号、名称或状态搜索",COLUMNS,0,210,103,525,24),
                control(hwnd,"EDIT","",FILTER,0x00810080,324,57,155,31),
                control(hwnd,"STATIC","尚未选择实例",SELECTION,0,208,518,515,24),
                control(hwnd,"EDIT","",EDIT_NAME,0x00810080,208,549,291,30),
                control(hwnd,"BUTTON","保存名称",RENAME,0x0001000B,520,547,184,34),
                control(hwnd,"STATIC","",STATUS,0,208,592,549,53),
                control(hwnd,"BUTTON","打开所选",BULK,0x0001000B,622,510,132,32),
            ];
            for i in 0..8 {
                let x=211+283*(i%2);
                let y=132+93*(i/2);
                let id=ROW_BASE+4*i;
                controls.push(control(hwnd,"BUTTON","",id,0x0001000B,x+9,y+7,210,31));
                controls.push(control(hwnd,"STATIC","",id+1,0,x+14,y+50,130,26));
                controls.push(control(hwnd,"BUTTON","打开 / 唤回",id+2,0x0001000B,x+148,y+46,109,29));
                controls.push(control(hwnd,"BUTTON","···",id+3,0x0001000B,x+224,y+7,33,31));
            }
            controls.push(control(hwnd,"STATIC","管理器行为",SETTINGS_TITLE,0,218,128,516,24));
            controls.push(control(hwnd,"STATIC","启动本管理器不会启动 Codex。\r\n槽位 1 仅供查看；槽位 2–8 使用各自的本地配置。\r\n登录请在官方 Codex 窗口中操作。",SETTINGS_BODY,0,218,322,532,84));
            controls.push(control(hwnd,"COMBOBOX","",DEFAULT_PICK,0x00210003,218,214,160,160));
            controls.push(control(hwnd,"BUTTON","保存默认槽位",CLEAR,0x0001000B,392,210,169,36));
            controls.push(control(hwnd,"STATIC","默认槽位只影响本管理器启动后的预选项。",SETTINGS_RESULT,0,218,259,532,31));
            if controls.iter().any(|ctrl| ctrl.is_null()) { return -1; }
            for slot in 2..=8 {

                SendMessageW(GetDlgItem(hwnd,DEFAULT_PICK),0x0143,0,wide(&format!("槽位 {slot}")).as_ptr() as isize);
            }
            let default = (load_default()-2) as usize;
            SELECTED=default as u8+2;
            SendMessageW(GetDlgItem(hwnd,DEFAULT_PICK),0x014E,default,0);
            show_page(hwnd,false);
            0
        }
        0x0113 if w==ROSTER_TIMER => {poll_roster(hwnd);0}
        0x002B if l != 0 => { draw_button(&*(l as *const OwnerDraw)); 1 }
        0x0014 => {
            let dc=w as Handle;
            box_fill(dc,&Rect{left:0,top:0,right:820,bottom:680},SHELL);
            box_fill(dc,&Rect{left:0,top:0,right:178,bottom:680},RAIL);
            if IsWindowVisible(GetDlgItem(hwnd,COLUMNS))!=0 {
                for i in 0..8 {
                    if ROW_IDS[i]!=0 {
                        let x=211+283*(i as i32%2);
                        let y=132+93*(i as i32/2);
                        pill(dc,&Rect{left:x,top:y,right:x+273,bottom:y+86},0x00FFFFFF,if ROW_IDS[i]==DROP || MULTI & (1<<ROW_IDS[i]) !=0 {ACCENT} else {0x00EEEAE4});
                        pill(dc,&Rect{left:x+9,top:y+46,right:x+145,bottom:y+74},0x00F8F3EA,0x00F8F3EA);
                        if ROW_IDS[i]>1 && can_drag(hwnd) { for j in 0..3 { box_fill(dc,&Rect{left:x+3,top:y+31+j*6,right:x+6,bottom:y+34+j*6},0x00B3AEAA); } }
                    }
                }
            }
            pill(dc,&Rect{left:199,top:511,right:777,bottom:645},0x00FFFFFF,0x00EEEAE4);
            1
        }
        0x0138 => {
            SetBkMode(w as Handle,1);
            SetTextColor(w as Handle, INK);
            GetStockObject(5) as isize
        }
        0x0201 if can_drag(hwnd) => {
            let id=hit_card(l);
            if id>1 { DRAG=id; DROP=id; SetCapture(hwnd); InvalidateRect(hwnd,null(),1); }
            0
        }
        0x0200 if DRAG>1 => {
            let id=hit_card(l);
            if DROP!=id { DROP=id; InvalidateRect(hwnd,null(),1); }
            0
        }
        0x0202 if DRAG>1 => {
            let from=DRAG;
            let to=hit_card(l);
            DRAG=0; DROP=0; ReleaseCapture();
            if to>1 && to!=from && can_drag(hwnd) {
                match crate::backend::move_to(from,to) {
                    Ok(())=>{ start_roster(hwnd,true); say(hwnd,"排序已保存；实例目录未移动。"); }
                    Err(e)=>say(hwnd,&format!("未保存排序：{e}")),
                }
            }
            InvalidateRect(hwnd,null(),1);
            0
        }
        0x0215 if DRAG>1 => { DRAG=0; DROP=0; InvalidateRect(hwnd,null(),1); 0 }
        0x0111 => {
            let id = (w & 0xffff) as i32;
            if (w >> 16) != 0 || l == 0 || l != GetDlgItem(hwnd,id) as isize { return 0; }
            match id {
                MANAGE => { show_page(hwnd,false); return 0; }
                SETTINGS => { show_page(hwnd,true); return 0; }
                CLEAR => {
                    let index = SendMessageW(GetDlgItem(hwnd,DEFAULT_PICK),0x0147,0,0);
                    if !(0..=6).contains(&index) { return 0; }
                    let slot = index as u8 + 2;
                    let message = match save_default(slot) {
                        Ok(()) => format!("已保存默认槽位 {slot}。下次启动管理器自动选中，不会打开 Codex。"),
                        Err(e) => format!("保存失败：{e}"),
                    };
                    SetWindowTextW(GetDlgItem(hwnd,SETTINGS_RESULT),wide(&message).as_ptr());
                    return 0;
                }
                _ => {}
            }
            if (ROW_BASE..ROW_BASE+32).contains(&id) {
                let group=((id-ROW_BASE)/4) as usize;
                let slot=ROW_IDS[group];
                if !(1..=8).contains(&slot) { return 0; }
                let action=(id-ROW_BASE)%4;
                let button=GetDlgItem(hwnd,ROW_BASE+4*group as i32);
                let mut buf=[0u16;128];
                let n=GetWindowTextW(button,buf.as_mut_ptr(),128).max(0) as usize;
                let label=String::from_utf16_lossy(&buf[..n]);
                let name=label.split_once("  ").map(|x|x.1).unwrap_or("");
                if action==0 { close_rename(hwnd); choose_many(hwnd,slot); selection(hwnd,slot,name); }
                else if slot>1 && action==2 {
                    close_rename(hwnd);
                    selection(hwnd,slot,name);
                    let result=crate::backend::open(slot).unwrap_or_else(|e|format!("未打开：{e}"));
                    say(hwnd,&format!("实例 {slot:02}：{result}"));
                } else if slot>1 && action==3 {
                    close_rename(hwnd); selection(hwnd,slot,name);
                    card_menu(hwnd,GetDlgItem(hwnd,id),slot,name);
                }
                return 0;
            }
            match id {
                REFRESH => { close_rename(hwnd); MULTI=0; refresh(hwnd); start_roster(hwnd,false); },
                BULK => {
                    close_rename(hwnd);
                    let mask=MULTI & visible_mask();
                    if mask==0 { say(hwnd,"请先选择独立实例。按住 Ctrl 可多选。"); }
                    else {
                        let mut summary=Vec::new();
                        for i in 0..8 {
                            let id=ROW_IDS[i];
                            if id>1 && mask & (1<<id)!=0 {
                                summary.push(format!("{id:02}：{}",crate::backend::open(id).unwrap_or_else(|e|format!("未打开：{e}"))));
                            }
                        }
                        say(hwnd,&summary.join("\r\n"));
                    }
                }
                NEW | RENAME => {
                    let mut buf=[0u16;128];
                    let edit=GetDlgItem(hwnd,EDIT_NAME);
                    let n=GetWindowTextW(edit,buf.as_mut_ptr(),128).max(0) as usize;
                    let name=String::from_utf16_lossy(&buf[..n]);
                    if id==NEW {
                        close_rename(hwnd);
                        match crate::backend::reserve("") {
                            Ok(slot)=>{ SELECTED=slot; start_roster(hwnd,true); say(hwnd,&format!("实例 {slot:02} 已创建，尚未启动。")); }
                            Err(e)=>say(hwnd,&format!("创建失败：{e}")),
                        }
                    } else if RENAME_TARGET<=1 { say(hwnd,"请从独立实例卡片的更多菜单进入重命名。"); }
                    else if name.trim().is_empty() { say(hwnd,"请先在名称框输入新名称。"); }
                    else {
                        match crate::backend::rename(RENAME_TARGET,name.trim()) {
                            Ok(())=>{ close_rename(hwnd); start_roster(hwnd,true); say(hwnd,"名称已更新。"); }
                            Err(e)=>say(hwnd,&format!("重命名失败：{e}")),
                        }
                    }
                }
                _=>{}
            }
            0
        }
        0x0082 => { KillTimer(hwnd,ROSTER_TIMER); WORKER.lock().unwrap_or_else(|e|e.into_inner()).take(); if TRAY_ADDED {let _=tray(hwnd,false);TRAY_ADDED=false;} if !UI_FONT.is_null() {DeleteObject(UI_FONT);UI_FONT=null_mut();} if !HEADING_FONT.is_null() {DeleteObject(HEADING_FONT);HEADING_FONT=null_mut();} PostQuitMessage(0); DefWindowProcW(hwnd,msg,w,l) }
        _ => DefWindowProcW(hwnd,msg,w,l),
    }
}

pub fn run() -> Result<(),String> {
    unsafe {
        let inst = GetModuleHandleW(null());
        let class = wide("CodexMoreNative");
        let wc = Class { style: 0, wndproc: Some(event), cls_extra: 0, wnd_extra: 0, instance: inst,
            icon: manager_icon(false), cursor: LoadCursorW(null_mut(),32512usize as *const u16),
            background: 16usize as Handle, menu: null(), name: class.as_ptr() };
        if RegisterClassW(&wc)==0 { return Err(format!("无法注册 Codex More 窗口：{}",std::io::Error::last_os_error())); }
        let wnd = CreateWindowExW(0x00010000,class.as_ptr(),wide("Codex More").as_ptr(),0x00CA0000 | 0x00020000,
            i32::MIN,i32::MIN,805,704,null_mut(),null_mut(),inst,null_mut());
        if wnd.is_null() { return Err(format!("无法创建 Codex More 窗口：{}",std::io::Error::last_os_error())); }
        SendMessageW(wnd,0x0080,0,manager_icon(true) as isize);
        SendMessageW(wnd,0x0080,1,manager_icon(false) as isize);
        ShowWindow(wnd,5);
        start_roster(wnd,false);
        let mut m: Message = std::mem::zeroed();
        loop {
            match GetMessageW(&mut m,null_mut(),0,0) {
                -1 => return Err(format!("窗口消息错误：{}",std::io::Error::last_os_error())),
                0 => return Ok(()),
                _ if m.msg==0x0100 && IsWindowVisible(GetDlgItem(wnd,COLUMNS))!=0 &&
                    (m.w==0x1b || (m.w==0x41 && GetKeyState(0x11)<0 &&
                    m.hwnd!=GetDlgItem(wnd,FILTER) && m.hwnd!=GetDlgItem(wnd,EDIT_NAME))) => {
                    if m.w==0x1b { MULTI=0; close_rename(wnd); if DRAG>0 {DRAG=0;DROP=0;ReleaseCapture();} }
                    else {MULTI=visible_mask();}
                    let count=MULTI.count_ones();
                    say(wnd,&format!("已选 {count} 个独立实例"));
                    InvalidateRect(wnd,null(),1);
                }
                _ if IsDialogMessageW(wnd,&mut m)==0 => { TranslateMessage(&m); DispatchMessageW(&m); }
                _ => {}
            }
        }
    }
}
