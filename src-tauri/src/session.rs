//! Contain cmd.exe and every descendant before the first instruction of the BAT.
use std::{ffi::{OsStr,c_void},mem::{size_of,zeroed},os::windows::ffi::OsStrExt,path::Path,sync::Mutex,time::{Duration,Instant}};
use windows_sys::Win32::{Foundation::{CloseHandle,HANDLE,INVALID_HANDLE_VALUE},System::{Diagnostics::ToolHelp::*,JobObjects::*,Threading::*},UI::Shell::IsUserAnAdmin};
use super::R;
struct Handle(HANDLE);
// Windows kernel handles are process-wide. All job mutations are serialized.
unsafe impl Send for Handle {}
impl Drop for Handle{fn drop(&mut self){unsafe{CloseHandle(self.0);}}}
fn error(op:&str)->String{format!("{}: {}",op,std::io::Error::last_os_error())}
fn wide(p:&OsStr)->Vec<u16>{p.encode_wide().chain(Some(0)).collect()}
static SESSION:Mutex<Option<Handle>>=Mutex::new(None);
fn lock()->R<std::sync::MutexGuard<'static,Option<Handle>>>{SESSION.lock().map_err(|_|"Ошибка блокировки сеанса".into())}
fn count(job:&Handle)->R<u32>{unsafe{let mut info:JOBOBJECT_BASIC_ACCOUNTING_INFORMATION=zeroed();if QueryInformationJobObject(job.0,JobObjectBasicAccountingInformation,&mut info as *mut _ as *mut c_void,size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,std::ptr::null_mut())==0{return Err(error("Проверка сеанса"))}Ok(info.ActiveProcesses)}}
fn scope_of(job:Option<&Handle>)->R<&'static str>{unsafe{
    let raw=CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS,0);if raw==INVALID_HANDLE_VALUE{return Err(error("Список процессов"))}let snapshot=Handle(raw);
    let mut entry:PROCESSENTRY32W=zeroed();entry.dwSize=size_of::<PROCESSENTRY32W>() as u32;
    if Process32FirstW(snapshot.0,&mut entry)==0{return Err(error("Чтение списка процессов"))}
    let mut managed=false;
    loop{let end=entry.szExeFile.iter().position(|&c|c==0).unwrap_or(entry.szExeFile.len());let n=String::from_utf16_lossy(&entry.szExeFile[..end]);
        if n.eq_ignore_ascii_case("winws.exe")||n.eq_ignore_ascii_case("winws2.exe"){
            let Some(j)=job else{return Ok("external")};let raw=OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION,0,entry.th32ProcessID);
            if raw.is_null(){return Ok("external")}let p=Handle(raw);let mut belongs=0;
            if IsProcessInJob(p.0,j.0,&mut belongs)==0||belongs==0{return Ok("external")}managed=true;
        }if Process32NextW(snapshot.0,&mut entry)==0{break}
    }Ok(if managed{"managed"}else{"off"})
}}
pub fn scope()->R<String>{let s=lock()?;Ok(scope_of(s.as_ref())?.into())}
pub fn launch(dir:&Path,name:&str)->R<()>{let mut s=lock()?;unsafe{
    if IsUserAnAdmin()==0{return Err("Для запуска стратегий закройте клиент через трей и откройте EXE от имени администратора. BAT не запущен.".into())}
    if let Some(j)=s.as_ref(){if count(j)?>0{return Err("Предыдущий сеанс ещё активен. Нажмите «Остановить».".into())}s.take();}
    if scope_of(None)?!="off"{return Err("Движок запущен вне этого клиента. Сначала остановите его в том окне или службе, где он запущен.".into())}
    let raw=CreateJobObjectW(std::ptr::null(),std::ptr::null());if raw.is_null(){return Err(error("Создание сеанса"))}let job=Handle(raw);
    let mut limits:JOBOBJECT_EXTENDED_LIMIT_INFORMATION=zeroed();limits.BasicLimitInformation.LimitFlags=JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    if SetInformationJobObject(job.0,JobObjectExtendedLimitInformation,&mut limits as *mut _ as *mut c_void,size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32)==0{return Err(error("Настройка сеанса"))}
    let cmd=std::path::PathBuf::from(std::env::var_os("SystemRoot").ok_or("Нет SystemRoot")?).join("System32/cmd.exe");let exe=wide(cmd.as_os_str());let mut line=wide(OsStr::new(&format!("cmd.exe /D /C call \"{}\"",name)));let cwd=wide(dir.as_os_str());
    let mut si:STARTUPINFOW=zeroed();si.cb=size_of::<STARTUPINFOW>() as u32;let mut pi:PROCESS_INFORMATION=zeroed();
    if CreateProcessW(exe.as_ptr(),line.as_mut_ptr(),std::ptr::null(),std::ptr::null(),0,CREATE_SUSPENDED|CREATE_NO_WINDOW,std::ptr::null(),cwd.as_ptr(),&si,&mut pi)==0{return Err(error("Запуск BAT"))}
    let process=Handle(pi.hProcess);let thread=Handle(pi.hThread);
    if AssignProcessToJobObject(job.0,process.0)==0{let e=error("Не удалось привязать BAT к сеансу");TerminateProcess(process.0,1);return Err(e)}
    if ResumeThread(thread.0)==u32::MAX{return Err(error("Не удалось запустить BAT"))}
    *s=Some(job);Ok(())
}}
pub fn stop()->R<()>{let mut s=lock()?;if let Some(j)=s.as_ref(){if count(j)?>0{
    if unsafe{TerminateJobObject(j.0,0)}==0{return Err(error("Остановка тестового сеанса"))}
    let deadline=Instant::now()+Duration::from_secs(4);while count(j)?>0{if Instant::now()>=deadline{return Err("Сеанс ещё завершается. Повторите остановку.".into())}std::thread::sleep(Duration::from_millis(40));}
}s.take();return Ok(())}if scope_of(None)?!="off"{return Err("Внешний движок не остановлен: он не принадлежит этому клиенту.".into())}Ok(())}
pub fn active()->bool{lock().ok().and_then(|s|s.as_ref().and_then(|j|count(j).ok())).unwrap_or(0)>0}
