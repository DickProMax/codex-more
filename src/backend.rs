use std::{fs, io::Write, path::{Path, PathBuf}, process::Command, thread, time::Duration};
use std::os::windows::{fs::{MetadataExt,OpenOptionsExt},process::CommandExt};

const DISCOVERY: &str = r#"
$p=@(Get-AppxPackage -Name OpenAI.Codex -ErrorAction Stop | Where-Object { $_.PackageFamilyName -ceq 'OpenAI.Codex_2p2nqsd0c76g0' -and $_.SignatureKind -eq 'Store' -and $_.Status -eq 'Ok' } | Select-Object -First 1)
if($p.Count -ne 1){throw 'Official Store package not found.'}
if((Split-Path $p[0].InstallLocation -Leaf) -cne $p[0].PackageFullName -or (Split-Path (Split-Path $p[0].InstallLocation) -Leaf) -ine 'WindowsApps'){throw 'Unexpected Store package path.'}
$x=Join-Path $p[0].InstallLocation 'app\ChatGPT.exe'
$s=Get-AuthenticodeSignature -LiteralPath $x -ErrorAction Stop
if($s.Status -ne 'Valid' -or $null -eq $s.SignerCertificate -or $s.SignerCertificate.GetNameInfo([Security.Cryptography.X509Certificates.X509NameType]::SimpleName,$false) -cne 'OpenAI OpCo, LLC'){throw 'Official signature not verified.'}
$x
$p[0].Version.ToString()
[Environment]::GetFolderPath([Environment+SpecialFolder]::LocalApplicationData)
"#;

const SCAN: &str = r#"
$ses=(Get-Process -Id $PID).SessionId
$path=$env:CODEX_MORE_SCAN_EXE
$slot=$env:CODEX_MORE_SCAN_SLOT
$base=$env:CODEX_MORE_SCAN_BASE
$q=[regex]::Escape([string]$slot)
$prefix='(?i)(?:^|\s)(?:--user-data-dir=(?:"'+$q+'"|'+$q+')|"--user-data-dir='+$q+'")(?=\s|$)'
foreach($p in @(Get-CimInstance Win32_Process -Filter "Name='ChatGPT.exe' OR Name='Codex.exe'")){
 if($p.SessionId -ne $ses){continue}
 if(-not $p.CommandLine){throw 'Cannot inspect a possible Codex process.'}
 if($p.CommandLine -match '(?i)\s--type(?:=|\s)'){continue}
 if($slot){
  if($p.CommandLine -notmatch $prefix){continue}
  if($p.ExecutablePath -ine $path){throw 'Secondary is using a different program version.'}
 }else{
  if($p.ExecutablePath -ine $path -or $p.CommandLine.IndexOf($base,[StringComparison]::OrdinalIgnoreCase) -ge 0 -or $p.CommandLine -match '(?i)\s--user-data-dir(?:=|\s)'){continue}
 }
 $p.ProcessId
}
"#;

fn system_root() -> Result<PathBuf,String> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    #[link(name="kernel32")]
    unsafe extern "system" { fn GetSystemDirectoryW(buffer:*mut u16,size:u32)->u32; }
    let mut buf=vec![0_u16;32768];
    let n=unsafe {GetSystemDirectoryW(buf.as_mut_ptr(),buf.len() as u32)} as usize;
    if n==0 || n>=buf.len(){ return Err("不能确认 Windows 系统目录。".into()); }
    Ok(PathBuf::from(OsString::from_wide(&buf[..n])))
}
fn ps_encoded(text:&str)->String {
    const ABC:&[u8;64]=b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes:Vec<u8>=text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut out=String::with_capacity(bytes.len().div_ceil(3)*4);
    for b in bytes.chunks(3) {
        let a=b[0]; let c=*b.get(1).unwrap_or(&0); let d=*b.get(2).unwrap_or(&0);
        out.push(ABC[(a>>2) as usize] as char);
        out.push(ABC[(((a&3)<<4)|(c>>4)) as usize] as char);
        out.push(if b.len()>1 {ABC[(((c&15)<<2)|(d>>6)) as usize] as char} else {'='});
        out.push(if b.len()>2 {ABC[(d&63) as usize] as char} else {'='});
    }
    out
}
const PROBE_DEADLINE:Duration=Duration::from_secs(10);

// Keep draining after the bounded capture size so an oversized pipe cannot
// deadlock the helper. Output and any errors are explicitly limited.
fn probe_capture(mut pipe:impl std::io::Read+Send+'static)->std::sync::mpsc::Receiver<Vec<u8>>{
    let (tx,rx)=std::sync::mpsc::sync_channel(1);
    thread::spawn(move||{
        const MAX:usize=64*1024;
        let mut result=Vec::new();
        let mut buf=[0;4096];
        loop {
            match pipe.read(&mut buf){
                Ok(0)=>break,
                Ok(n)=>result.extend_from_slice(&buf[..n.min(MAX-result.len())]),
                Err(e) if e.kind()==std::io::ErrorKind::Interrupted=>continue,
                Err(_)=>break
            }
        }
        let _=tx.send(result);
    });
    rx
}

fn bounded_probe(cmd:&mut Command,timeout:Duration)->Result<std::process::Output,String>{
    use std::{process::{Output,Stdio},time::Instant};
    let mut child=cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped())
        .spawn().map_err(|_|"Windows 只读检查未能运行。".to_string())?;
    let deadline=Instant::now()+timeout;
    let stdout=probe_capture(child.stdout.take().ok_or("缺少检查输出管道。")?);
    let stderr=probe_capture(child.stderr.take().ok_or("缺少检查错误管道。")?);
    let status=loop {
        match child.try_wait(){
            Ok(Some(status))=>break status,
            Ok(None) if Instant::now()<deadline=>thread::sleep(Duration::from_millis(30)),
            Ok(None)=>{
                // Never search by PID/name or stop any existing Codex process.
                // Only this exact read-only PowerShell child can be stopped.
                let _=child.kill();
                return Err("Windows 只读检查超时（已结束本次查询，未操作已有 Codex）。".into());
            }
            Err(_)=>{let _=child.kill();return Err("Windows 只读检查状态不可用。".into());}
        }
    };
    let receive=|pipe:&std::sync::mpsc::Receiver<Vec<u8>>|pipe.recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .map_err(|_|"Windows 只读检查输出超时或不完整。".to_string());
    Ok(Output{status,stdout:receive(&stdout)?,stderr:receive(&stderr)?})
}
fn ps(script:&str,pairs:&[(&str,&Path)])->Result<String,String>{
    let exe=system_root()?.join("WindowsPowerShell/v1.0/powershell.exe");
    let native_modules=exe.parent().ok_or("Windows PowerShell path missing.")?.join("Modules");
    let mut cmd=Command::new(exe);
    cmd.env("PSModulePath",native_modules);
    cmd.creation_flags(0x08000000).args(["-NoLogo","-NonInteractive","-NoProfile","-EncodedCommand"])
        .arg(ps_encoded(&format!("$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'; [Console]::OutputEncoding=[System.Text.UTF8Encoding]::new($false); {script}")));
    for (k,v) in pairs {cmd.env(k,v);}
    let out=bounded_probe(&mut cmd,PROBE_DEADLINE)?;
    if !out.status.success() {
        let stderr=String::from_utf8_lossy(&out.stderr);
        let stage=if pairs.is_empty() {"官方安装包"} else {"本机进程"};
        let reason=["AccessDenied","UnauthorizedAccess","CommandNotFoundException","ParameterBindingException","ParameterArgumentValidationErrorNullNotAllowed","ParserError","ArgumentNullException","Cannot inspect a possible Codex process","Official Store package not found","Official signature not verified","Unexpected Store package path","InvalidPublicKey","Get-AppxPackage","ValidateScript","CouldNotAutoloadMatchingModule"].into_iter().find(|s|stderr.contains(s)).unwrap_or("未返回可识别的错误码");
        return Err(format!("Windows {stage}检查失败（{reason}），未继续。"));
    }
    String::from_utf8(out.stdout).map_err(|_|"Windows 检查结果无效。".into())
}
fn safe_path(path:&Path)->Result<(),String>{
    for p in path.ancestors().filter(|p|!p.as_os_str().is_empty()){
        match fs::symlink_metadata(p){
            Ok(m) if m.file_attributes() & 0x400 != 0 => return Err("拒绝链接、挂载点或重解析路径。".into()),
            Ok(_)=>(),Err(e) if e.kind()==std::io::ErrorKind::NotFound=>(),Err(_)=>return Err("不能确认路径安全。".into()),
        }
    }
    Ok(())
}
struct App{exe:PathBuf,version:String,base:PathBuf}
fn discovery()->Result<App,String>{
    let text=ps(DISCOVERY,&[])?;
    let lines:Vec<_>=text.lines().collect();
    if lines.len()!=3 || lines.iter().any(|v|v.is_empty()){return Err("Windows 应用检查结果不完整。".into());}
    let exe=PathBuf::from(lines[0]);
    let local=PathBuf::from(lines[2]);
    for path in [&exe,&local] {
      use std::path::{Component,Prefix};
      if !path.is_absolute() || !matches!(path.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_))) || path.to_string_lossy().contains('"'){return Err("只允许普通本地磁盘路径。".into());}
      safe_path(path)?;
    }
    Ok(App{exe,version:lines[1].into(),base:local.join("CodexDesktopIsolatedLauncher")})
}
struct Slot {id:String,root:PathBuf,home:PathBuf,electron:PathBuf,sqlite:PathBuf,marker:PathBuf,lock:PathBuf}
fn layout(app:&App,n:u8)->Result<Slot,String>{
    let id=match n {2=>"second".into(),3..=8=>format!("slot-{n}"),_=>return Err("只可打开二至八号，原版保持不变。".into())};
    let root=app.base.join(&id);
    let s=Slot{home:root.join("codex-home"),electron:root.join("electron-data"),sqlite:root.join("sqlite"),marker:root.join("launcher-v1.marker"),lock:app.base.join(format!(".launch-{id}.lock")),root,id};
    for p in [&s.root,&s.home,&s.electron,&s.sqlite,&s.marker,&s.lock,&s.home.join("config.toml")] {safe_path(p)?;}
    if s.root.exists(){
        let info=fs::metadata(&s.marker).map_err(|_|"目录没有本工具的所有权标记，不使用。".to_string())?;
        if !info.is_file() || info.len()>96 || fs::read_to_string(&s.marker).map_err(|_|"槽位标记不可读。".to_string())?.trim()!=format!("codex-isolated-launcher-v1:{}",s.id){return Err("槽位目录不属于启动器；不会覆盖。".into());}
        if [&s.home,&s.electron,&s.sqlite].iter().any(|p|!p.is_dir()){return Err("已有槽位的隔离目录不完整；不会覆盖。".into());}
    }
    Ok(s)
}
fn scan(app:&App,slot:Option<&Slot>)->Result<Vec<u32>,String>{
    let text=ps(SCAN,&[("CODEX_MORE_SCAN_EXE",&app.exe),("CODEX_MORE_SCAN_BASE",&app.base),("CODEX_MORE_SCAN_SLOT",slot.map(|s|s.electron.as_path()).unwrap_or(Path::new("")))])?;
    text.lines().map(|s|s.parse().map_err(|_|"进程列表不可验证。".to_string())).collect()
}
fn file_new(path:&Path,data:&str)->Result<(),String>{
    fs::OpenOptions::new().write(true).create_new(true).open(path)
        .and_then(|mut f|f.write_all(data.as_bytes())).map_err(|e|format!("不能创建新的配置文件：{e}"))
}
fn prepare(slot:&Slot)->Result<(),String>{
    let config=slot.home.join("config.toml");
    if slot.root.exists() {
        let meta=fs::metadata(&config).map_err(|_|"不能确认配置文件。".to_string())?;
        if meta.len()>9_000 || !meta.is_file() || fs::read_to_string(&config).map_err(|_|"不能确认配置文件。".to_string())?.trim() != "cli_auth_credentials_store = \"file\"" {
            return Err("现有隔离配置与安全基线不同，已保留原样并停止。".into());
        }
    } else {
        for dir in [&slot.home,&slot.electron,&slot.sqlite] {
            fs::create_dir_all(dir).map_err(|e|format!("创建隔离目录失败：{e}"))?;
            safe_path(dir)?;
        }
        file_new(&config,"cli_auth_credentials_store = \"file\"\n")?;
        file_new(&slot.marker,&format!("codex-isolated-launcher-v1:{}\n",slot.id))?;
    }
    Ok(())
}
pub fn status(slot:u8)->Result<String,String>{
    let app=discovery()?;
    if slot==1{
       let n=scan(&app,None)?.len();
       return Ok(format!("官方签名 · {} · 检测到 {} 个原版主进程（只读）",app.version,n));
    }
    let slot=layout(&app,slot)?;
    let n=scan(&app,Some(&slot))?.len();
    Ok(if n>1 {"状态异常：检测到多个主进程".into()} else if n==1 {"已运行 · 登录状态请在该窗口内查看".into()} else if slot.root.exists() {"未运行 · 已有隔离目录".into()} else {"未创建隔离配置".into()})
}
pub fn open(n:u8)->Result<String,String>{
    let app=discovery()?;
    let s=layout(&app,n)?;
    fs::create_dir_all(&app.base).map_err(|e|format!("无法创建隔离目录：{e}"))?;
    safe_path(&s.lock)?;
    let _lock=fs::OpenOptions::new().write(true).create(true).truncate(false).share_mode(0).open(&s.lock).map_err(|_|"槽位正在打开或锁文件不可用；没有启动程序。".to_string())?;
    let s=layout(&app,n)?;
    let before=scan(&app,Some(&s))?;
    if before.len()>1{return Err("槽位有多个主进程；停止，未关闭现有窗口。".into());}
    prepare(&s)?;
    let mut cmd=Command::new(&app.exe);
    // Build one argument with std's Windows quoting. No shell or global environment.
    let mut arg=std::ffi::OsString::from("--user-data-dir=");
    arg.push(&s.electron);
    cmd.arg(arg).current_dir(app.exe.parent().ok_or("不能确认应用目录。")?);
    for (k,_) in std::env::vars_os(){
        let upper=k.to_string_lossy().to_ascii_uppercase();
        if ["CODEX_","OPENAI_","CHATGPT_","ELECTRON_","NODE_","ANTHROPIC_","GEMINI_","GOOGLE_API_","AZURE_OPENAI_"].iter().any(|p|upper.starts_with(p)) ||
            ["HTTP_PROXY","HTTPS_PROXY","ALL_PROXY","NO_PROXY","SSLKEYLOGFILE","SSL_CERT_FILE","REQUESTS_CA_BUNDLE","CURL_CA_BUNDLE"].contains(&upper.as_str()){cmd.env_remove(k);}
    }
    let mut child=cmd.env("CODEX_HOME",&s.home).env("CODEX_ELECTRON_USER_DATA_PATH",&s.electron).env("CODEX_SQLITE_HOME",&s.sqlite).spawn().map_err(|e|format!("官方程序未启动：{e}"))?;
    for _ in 0..12{
        thread::sleep(Duration::from_millis(250));
        let after=scan(&app,Some(&s))?;
        let exited=child.try_wait().map_err(|_|"不能确认启动结果。".to_string())?;
        if before.is_empty() && after==[child.id()] && exited.is_none(){return Ok(format!("二号及以上独立窗口已请求启动 (PID {})；请核对窗口后手动登录。",child.id()));}
        if before.len()==1 && after==before && exited.is_some_and(|x|x.success()){return Ok(format!("已请求唤醒原槽位窗口 (PID {})；窗口可见性请核对。",before[0]));}
    }
    Err("未确认预期的槽位进程结果；未停止任何进程，请先核对窗口再重试。".into())
}
pub fn check()->Result<String,String>{status(1)}
pub fn self_test()->Result<String,String>{
    let app=App{exe:PathBuf::new(),version:String::new(),base:std::env::temp_dir().join(format!("CodexMoreBackendCheck-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|_|"clock")?.as_nanos()))};
    let two=layout(&app,2)?;
    let three=layout(&app,3)?;
    let eight=layout(&app,8)?;
    if two.id!="second" || three.id!="slot-3" || eight.id!="slot-8" || two.home==three.home || two.electron==eight.electron || app.base.exists() || layout(&app,1).is_ok() || layout(&app,9).is_ok(){return Err("隔离映射自检失败。".into());}
    Ok("无写入测试通过：V1/V2 二号配置复用、独立槽位、无效槽位拒绝。".into())
}
pub struct Entry {
    pub id:u8,
    pub name:String,
    pub state:String,
}

use std::collections::BTreeMap;
#[repr(C)]
struct Guid { a:u32,b:u16,c:u16,d:[u8;8] }
#[link(name="shell32")]
unsafe extern "system" { fn SHGetKnownFolderPath(id:*const Guid,flags:u32,token:isize,path:*mut *mut u16)->i32; }
#[link(name="ole32")]
unsafe extern "system" { fn CoTaskMemFree(p:*mut std::ffi::c_void); }
#[link(name="kernel32")]
unsafe extern "system" { fn MoveFileExW(a:*const u16,b:*const u16,flags:u32)->i32; }

fn local_folder()->Result<PathBuf,String>{
    use std::{ffi::OsString,os::windows::ffi::OsStringExt};
    let guid=Guid{a:0xf1b32785,b:0x6fba,c:0x4fcf,d:[0x9d,0x55,0x7b,0x8e,0x7f,0x15,0x70,0x91]};
    let mut ptr=std::ptr::null_mut();
    let rc=unsafe{SHGetKnownFolderPath(&guid,0,0,&mut ptr)};
    if rc<0 || ptr.is_null(){return Err("不能读取 Windows 本地应用数据目录。".into());}
    let p=unsafe{
        let mut len=0;
        while *ptr.add(len)!=0 {len+=1;}
        let p=PathBuf::from(OsString::from_wide(std::slice::from_raw_parts(ptr,len)));
        CoTaskMemFree(ptr.cast()); p
    };
    if !matches!(p.components().next(),Some(std::path::Component::Prefix(x)) if matches!(x.kind(),std::path::Prefix::Disk(_))) {return Err("只允许普通本地磁盘路径。".into());}
    safe_path(&p)?;
    Ok(p)
}

fn default_name(id:u8)->String {format!("实例 {id:02}")}
fn valid_name(name:&str)->bool {
    !name.is_empty() && name.trim()==name && name.chars().count()<=32
        && !name.chars().any(|c| c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
}
fn parse_metadata(text:&str)->Result<BTreeMap<u8,String>,String>{
    let mut result=BTreeMap::new();
    let mut lines=text.lines();
    if lines.next()!=Some("codex-more-roster-v1"){return Err("名单文件版本未知，已保留原文件。".into());}
    for line in lines {
        let (key,val)=line.split_once('\t').ok_or("名单格式无效，已保留原文件。")?;
        let id=key.parse::<u8>().map_err(|_|"名单编号无效。")?;
        if !(2..=8).contains(&id) || key.len()!=1 || !valid_name(val) || result.insert(id,val.into()).is_some(){return Err("名单包含无效或重复项，已保留原文件。".into());}
    }
    Ok(result)
}
fn metadata_file(local:&Path)->PathBuf {local.join("CodexMoreManager").join("roster-v1.txt")}
fn read_metadata(file:&Path)->Result<BTreeMap<u8,String>,String>{
    safe_path(file)?;
    match fs::metadata(file){
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(BTreeMap::new()),
        Ok(m) if m.is_file() && m.len()<=8192=>parse_metadata(&fs::read_to_string(file).map_err(|_|"名单文件无法读取。")?),
        _=>Err("名单文件位置或类型异常，未修改。".into())
    }
}
fn write_metadata(file:&Path,entries:&BTreeMap<u8,String>)->Result<(),String>{
    let mut text=String::from("codex-more-roster-v1\n");
    for (id,name) in entries {text.push_str(&format!("{id}\t{name}\n"));}
    write_manager_file(file,&text)
}
fn write_manager_file(file:&Path,text:&str)->Result<(),String>{
    use std::os::windows::ffi::OsStrExt;
    safe_path(file)?;
    let temp=file.with_extension(format!("{}.{}.tmp",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|_|"时钟无法确认。")?.as_nanos()));
    let mut f=fs::OpenOptions::new().write(true).create_new(true).open(&temp).map_err(|e|format!("写入名单失败：{e}"))?;
    let wrote=f.write_all(text.as_bytes()).and_then(|_|f.sync_all());
    drop(f);
    let result=wrote.and_then(|_|{
        let from:Vec<_>=temp.as_os_str().encode_wide().chain(Some(0)).collect();
        let to:Vec<_>=file.as_os_str().encode_wide().chain(Some(0)).collect();
        if unsafe{MoveFileExW(from.as_ptr(),to.as_ptr(),1|8)}!=0 {Ok(())} else {Err(std::io::Error::last_os_error())}
    });
    if result.is_err(){let _=fs::remove_file(&temp);}
    result.map_err(|e|format!("保存名单失败：{e}"))
}
fn slot_name(id:u8)->String {if id==2 {"second".into()} else {format!("slot-{id}")}}
fn inventory_app(local:&Path)->App{App{exe:PathBuf::new(),version:String::new(),base:local.join("CodexDesktopIsolatedLauncher")}}
fn occupied(base:&Path,id:u8)->bool{
    match fs::symlink_metadata(base.join(slot_name(id))) {Err(e) if e.kind()==std::io::ErrorKind::NotFound=>false,_=>true}
}
fn edit_metadata(local:&Path,change:impl FnOnce(&App,&mut BTreeMap<u8,String>)->Result<u8,String>)->Result<u8,String>{
    let disk=inventory_app(local);
    let file=metadata_file(local);
    safe_path(&file)?;
    let parent=file.parent().ok_or("名单路径无效。")?;
    fs::create_dir_all(parent).map_err(|e|format!("管理器目录不可写：{e}"))?;
    let lock=parent.join("roster-v1.lock");
    safe_path(&lock)?;
    let _lock=fs::OpenOptions::new().write(true).create(true).truncate(false).share_mode(0).open(lock).map_err(|_|"名单正在被另一个管理器更新，稍后重试。")?;
    let mut list=read_metadata(&file)?;
    let updated=change(&disk,&mut list)?;
    safe_path(&file)?;
    write_metadata(&file,&list)?;
    Ok(updated)
}
pub fn reserve(name:&str)->Result<u8,String>{reserve_at(&local_folder()?,name)}
fn reserve_at(local:&Path,name:&str)->Result<u8,String>{
    let name=name.trim();
    if !name.is_empty() && !valid_name(name){return Err("名称限 1–32 个可见字符。".into());}
    edit_metadata(local,|disk,list|{
        let id=(2..=8).find(|i|!list.contains_key(i) && !occupied(&disk.base,*i)).ok_or("没有可用的隔离编号。")?;
        list.insert(id,if name.is_empty(){default_name(id)}else{name.into()});
        Ok(id)
    })
}
pub fn rename(id:u8,name:&str)->Result<(),String>{rename_at(&local_folder()?,id,name)}
fn rename_at(local:&Path,id:u8,name:&str)->Result<(),String>{
    let name=name.trim();
    if !(2..=8).contains(&id) || !valid_name(name){return Err("仅可为隔离实例更改显示名称，限 1–32 个可见字符。".into());}
    edit_metadata(local,|disk,list|{
        if !list.contains_key(&id) && !layout(disk,id).is_ok_and(|s|s.root.is_dir()){return Err("找不到已登记或已验证的隔离实例。".into());}
        list.insert(id,name.into());
        Ok(id)
    }).map(|_|())
}
const ROSTER_SCAN:&str=r#"
$ses=(Get-Process -Id $PID).SessionId
$exe=$env:CODEX_MORE_SCAN_EXE
$base=$env:CODEX_MORE_SCAN_BASE
function Get-WindowState($proc) {
 try {
  $native=Get-Process -Id $proc.ProcessId -ErrorAction Stop
  if($native.SessionId -ne $ses -or $native.Path -ine $exe){return 'unknown'}
  if($native.MainWindowHandle -ne 0){return 'window'}
  return 'background'
 }catch{return 'unknown'}
}
foreach($p in @(Get-CimInstance Win32_Process -Filter "Name='ChatGPT.exe' OR Name='Codex.exe'")){
 if($p.SessionId -ne $ses){continue}
 if(-not $p.CommandLine){throw 'Cannot inspect a possible Codex process.'}
 $line=$p.CommandLine
 if($line -match '(?i)\s--type(?:=|\s)'){continue}
 $found=$false
 foreach($i in 2..8){
  $name=if($i -eq 2){'second'}else{"slot-$i"}
  $q=[regex]::Escape((Join-Path $base "$name\electron-data"))
  $rx='(?i)(?:^|\s)(?:--user-data-dir=(?:"'+$q+'"|'+$q+')|"--user-data-dir='+$q+'")(?=\s|$)'
  if($line -match $rx){
    if($p.ExecutablePath -ieq $exe){"$i=$(Get-WindowState $p)"}else{"$i=unknown"}
    $found=$true;break
  }
 }
 if(-not $found -and $p.ExecutablePath -ieq $exe -and $line.IndexOf($base,[StringComparison]::OrdinalIgnoreCase) -lt 0 -and $line -notmatch '(?i)\s--user-data-dir(?:=|\s)'){"1=$(Get-WindowState $p)"}
}
"#;
fn roster_states(app:&App)->Result<[u8;9],String>{
    let text=ps(ROSTER_SCAN,&[("CODEX_MORE_SCAN_EXE",&app.exe),("CODEX_MORE_SCAN_BASE",&app.base)])?;
    let mut states=[0;9];
    for line in text.lines() {
        let (key,value)=line.split_once('=').ok_or("进程批量状态不可验证。")?;
        let id=key.parse::<usize>().map_err(|_|"进程编号不可验证。")?;
        if !(1..=8).contains(&id){return Err("进程编号不可验证。".into());}
        states[id]=match (states[id],value) {(0,"window")=>1,(0,"background")=>2,(_,"window"|"background"|"unknown")=>3,_=>return Err("进程批量状态不可验证。".into())};
    }
    Ok(states)
}
pub fn roster()->Result<Vec<Entry>,String>{
    let local=local_folder()?;
    let disk=inventory_app(&local);
    let list=read_metadata(&metadata_file(&local))?;
    let live=discovery().and_then(|app|{
        if app.base!=disk.base{return Err("系统发现的配置目录不一致。".into());}
        roster_states(&app)
    }).ok();
    let mut entries=roster_entries(&disk,&list,live);
    if let Ok(order)=read_order(&order_file(&local)){sort_entries(&mut entries,&order);}
    Ok(entries)
}
fn roster_entries(disk:&App,list:&BTreeMap<u8,String>,live:Option<[u8;9]>)->Vec<Entry>{
    let state=|id:usize|->String{match live.map(|v|v[id]){Some(0)=>"未运行",Some(1)=>"有窗口",Some(2)=>"后台运行",_=>"状态未知"}.into()};
    let mut result=vec![Entry{id:1,name:"原版 Codex".into(),state:state(1)}];
    for id in 2..=8{
        let valid=layout(&disk,id);
        let existing=valid.as_ref().is_ok_and(|s|s.root.is_dir());
        if list.contains_key(&id) || existing {
            result.push(Entry{id,name:list.get(&id).cloned().unwrap_or_else(||default_name(id)),
                state:if valid.is_err(){"状态未知".into()}else{state(id as usize)}});
        }
    }
    result
}

#[cfg(test)]
mod roster_tests {
    use super::*;
    #[test] fn isolated_roster_round_trip(){
        let local=std::env::temp_dir().join(format!("CodexMoreMockRoster-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        // Test files exist only inside a unique fixture directory; no live repository or profile.
        assert!(local.starts_with(std::env::temp_dir()));
        fs::create_dir(&local).unwrap();
        let disk=inventory_app(&local);
        let second=layout(&disk,2).unwrap();
        prepare(&second).unwrap();
        let auth=second.home.join("auth.json");
        file_new(&auth,"mock-sentinel-not-an-account").unwrap();
        let file=metadata_file(&local);
        let states=[0,1,1,0,0,0,0,0,0];
        let ids=|m:&BTreeMap<u8,String>|roster_entries(&disk,m,Some(states)).iter().map(|e|e.id).collect::<Vec<_>>();
        assert_eq!(ids(&read_metadata(&file).unwrap()),[1,2]);
        assert_eq!(reserve_at(&local,"").unwrap(),3);
        assert_eq!(ids(&read_metadata(&file).unwrap()),[1,2,3]);
        assert!(!layout(&disk,3).unwrap().root.exists());
        assert!(rename_at(&local,1,"禁止").is_err());
        assert!(rename_at(&local,4,"未建").is_err());
        assert!(rename_at(&local,2,"名称\tbad").is_err());
        rename_at(&local,2,"设备 B").unwrap();
        let list=read_metadata(&file).unwrap();
        assert_eq!(list.get(&2).unwrap(),"设备 B");
        assert_eq!(layout(&disk,2).unwrap().root,second.root);
        assert_eq!(fs::read_to_string(auth).unwrap(),"mock-sentinel-not-an-account");
        assert!(move_to_at(&local,1,2).is_err());
        assert!(move_to_at(&local,2,7).is_err());
        move_to_at(&local,3,2).unwrap();
        let order=read_order(&order_file(&local)).unwrap();
        assert_eq!(order,[3,2]);
        let mut all=roster_entries(&disk,&read_metadata(&file).unwrap(),None);
        sort_entries(&mut all,&order);
        assert_eq!(all.iter().map(|e| e.id).collect::<Vec<_>>(),[1,3,2]);
        assert_eq!(reserve_at(&local,"新建").unwrap(),4);
        let mut all=roster_entries(&disk,&read_metadata(&file).unwrap(),None);
        sort_entries(&mut all,&order);
        assert_eq!(all.iter().map(|e| e.id).collect::<Vec<_>>(),[1,3,2,4]);
        move_to_at(&local,3,4).unwrap();
        assert_eq!(read_order(&order_file(&local)).unwrap(),[2,4,3]);
        assert!(parse_order("codex-more-order-v1\n2\n2\n").is_err());
        assert!(!layout(&disk,4).unwrap().root.exists());
        // Keep cleanup explicitly constrained to the unique test-only directory.
        let real=fs::canonicalize(&local).unwrap();
        let temp=fs::canonicalize(std::env::temp_dir()).unwrap();
        assert_eq!(real.parent(),Some(temp.as_path()));
        assert!(real.file_name().unwrap().to_string_lossy().starts_with("CodexMoreMockRoster-"));
        fs::remove_dir_all(real).unwrap();
    }
    #[test] fn validates_metadata(){
        assert!(parse_metadata("bad\n").is_err());
        assert!(parse_metadata("codex-more-roster-v1\n1\tOriginal\n").is_err());
        assert!(parse_metadata("codex-more-roster-v1\n2\tA\n2\tB\n").is_err());
        assert!(parse_metadata("codex-more-roster-v1\n2\t\u{202e}B\n").is_err());
        let result=parse_metadata("codex-more-roster-v1\n7\t后建\n2\t实例 02\n").unwrap();
        assert_eq!(result.keys().copied().collect::<Vec<_>>(),[2,7]);
    }
}
fn order_file(local:&Path)->PathBuf{metadata_file(local).with_file_name("order-v1.txt")}
fn parse_order(contents:&str)->Result<Vec<u8>,String>{
    let mut lines=contents.lines();
    if lines.next()!=Some("codex-more-order-v1"){return Err("排序文件版本未知，已保留原样。".into());}
    let mut order=Vec::new();
    for line in lines{
        let n=line.parse::<u8>().map_err(|_|"排序文件含无效编号。")?;
        if line.len()!=1 || !(2..=8).contains(&n) || order.contains(&n){return Err("排序文件含无效或重复编号。".into());}
        order.push(n);
    }
    Ok(order)
}
fn read_order(file:&Path)->Result<Vec<u8>,String>{
    safe_path(file)?;
    match fs::metadata(file){
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(Vec::new()),
        Ok(m) if m.is_file() && m.len()<=128=>parse_order(&fs::read_to_string(file).map_err(|_|"无法读取排序文件。")?),
        _=>Err("排序文件异常，未修改。".into())
    }
}
fn sort_entries(entries:&mut [Entry],order:&[u8]){
    entries.sort_by_key(|e| if e.id==1{(0,0)} else if let Some(pos)=order.iter().position(|id|*id==e.id){(1,pos)}else{(2,e.id as usize)});
}
pub fn move_to(source:u8,target:u8)->Result<(),String>{move_to_at(&local_folder()?,source,target)}
fn move_to_at(local:&Path,source:u8,target:u8)->Result<(),String>{
    if !(2..=8).contains(&source) || !(2..=8).contains(&target){return Err("原版 01 固定，不能拖动或移到它前面。".into());}
    let disk=inventory_app(local);
    let roster=metadata_file(local);
    let parent=roster.parent().ok_or("排序路径无效。")?;
    let order=order_file(local);
    safe_path(&order)?;
    fs::create_dir_all(parent).map_err(|e|format!("管理器目录不可写：{e}"))?;
    let lock=parent.join("roster-v1.lock");
    safe_path(&lock)?;
    let _guard=fs::OpenOptions::new().write(true).create(true).truncate(false).share_mode(0).open(lock).map_err(|_|"名单正在被更新，稍后重试。")?;
    let mut entries=roster_entries(&disk,&read_metadata(&roster)?,None);
    sort_entries(&mut entries,&read_order(&order)?);
    let mut ids:Vec<u8>=entries.iter().map(|e|e.id).filter(|id|*id!=1).collect();
    let source_index=ids.iter().position(|id|*id==source).ok_or("只能拖动已有的隔离实例。")?;
    let target_index=ids.iter().position(|id|*id==target).ok_or("目标必须是已有的隔离实例。")?;
    if source==target{return Ok(());}
    ids.remove(source_index);
    ids.insert(target_index,source);
    let mut formatted=String::from("codex-more-order-v1\n");
    for id in ids{formatted.push_str(&format!("{id}\n"));}
    write_manager_file(&order,&formatted)
}
#[cfg(test)]
mod probe_tests {
    use super::*;
    #[test]
    fn stalled_read_only_probe_is_bounded(){
        let exe=system_root().unwrap().join("WindowsPowerShell/v1.0/powershell.exe");
        let mut cmd=Command::new(exe);
        cmd.creation_flags(0x08000000).args(["-NoProfile","-NonInteractive","-EncodedCommand"])
            .arg(ps_encoded("[System.Threading.Thread]::Sleep(5000);"));
        let start=std::time::Instant::now();
        match bounded_probe(&mut cmd,Duration::from_millis(200)){
            Err(e)=>assert!(e.contains("超时"),"{e}"),
            Ok(_)=>panic!("sleeping probe was not bounded")
        }
        assert!(start.elapsed()<Duration::from_secs(3));
    }
}