use super::session;
use std::{fs,time::{Duration,Instant}};
use windows_sys::Win32::{Foundation::CloseHandle,System::Threading::{OpenProcess,WaitForSingleObject}};
// Deliberately does not install Flowseal, change DNS or launch winws. Tests the
// failure mode where cmd started a child but no engine ever appeared.
#[test]
fn stop_wrapper_and_child_even_when_engine_never_started(){
    let dir=std::env::temp_dir().join(format!("nsz-job-test-{}",std::process::id()));
    fs::create_dir_all(&dir).unwrap();let marker=dir.join("pid.txt");let _=fs::remove_file(&marker);
    fs::write(dir.join("general.bat"),b"@echo off\r\npowershell.exe -NoProfile -NonInteractive -Command \"[IO.File]::WriteAllText('pid.txt',[string]$PID); Start-Sleep -Seconds 40\"\r\n").unwrap();
    session::launch(&dir,"general.bat").expect("test requires elevated Windows runner");
    let deadline=Instant::now()+Duration::from_secs(15);let pid=loop{if let Some(pid)=fs::read_to_string(&marker).ok().and_then(|s|s.trim().parse::<u32>().ok()){break pid}assert!(Instant::now()<deadline,"child not started");std::thread::sleep(Duration::from_millis(50))};
    assert!(session::active());assert_eq!(session::scope().unwrap(),"off");
    let child=unsafe{OpenProcess(0x00100000,0,pid)};assert!(!child.is_null());
    session::stop().unwrap();assert!(!session::active());assert_eq!(unsafe{WaitForSingleObject(child,2000)},0);unsafe{CloseHandle(child)};
    session::stop().unwrap();fs::remove_dir_all(dir).unwrap();
}
