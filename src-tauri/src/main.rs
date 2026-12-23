#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use std::{fs,io::{self,Read},path::PathBuf,process::Command,time::{Duration,Instant},os::windows::process::CommandExt,sync::Mutex};
use tauri::{Manager,AppHandle,Emitter,menu::{Menu,MenuItem},tray::TrayIconBuilder};
use serde_json::{json,Value};
use sha2::{Sha256,Digest};
mod session;
#[cfg(test)] mod session_tests;
type R<T> = Result<T,String>;
static UPDATE:Mutex<()> = Mutex::new(());
fn err(e:impl std::fmt::Display)->String{e.to_string()}
fn home(a:&AppHandle)->R<PathBuf>{a.path().app_local_data_dir().map_err(err)}
fn valid(s:&str)->bool{!s.is_empty()&&s.len()<100&&s.bytes().all(|c|c.is_ascii_alphanumeric()||b".-_".contains(&c))&&!s.starts_with('.')}
fn tag(a:&AppHandle)->String{home(a).ok().and_then(|p|fs::read_to_string(p.join("current")).ok()).filter(|s|valid(s)).unwrap_or_default()}
fn root(a:&AppHandle)->R<PathBuf>{let t=tag(a);if t.is_empty(){return Err("Сначала установите пакет в разделе обновлений".into())}let p=home(a)?.join(t);if p.join("bin").is_dir(){return Ok(p)}for d in fs::read_dir(p).map_err(err)?.flatten(){if d.path().join("bin").is_dir(){return Ok(d.path())}}Err("Не найдена папка bin".into())}
fn system(exe:&str)->Command{let mut c=Command::new(PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(||"C:\\Windows".into())).join("System32").join(exe));c.creation_flags(0x08000000);c}
fn service_state()->&'static str{match system("sc.exe").args(["query","zapret"]).output(){Ok(o)if o.status.success()=>{let s=String::from_utf8_lossy(&o.stdout);if s.contains("STOP_PENDING"){"stop_pending"}else if s.contains("START_PENDING"){"start_pending"}else if s.contains("RUNNING"){"running"}else if s.contains("STOPPED"){"stopped"}else{"unknown"}}_=>"absent"}}
fn stop_zapret_service()->R<bool>{match service_state(){"absent"|"stopped"=>return Ok(false),_=>{}}let _=system("sc.exe").args(["stop","zapret"]).output();let deadline=Instant::now()+Duration::from_secs(20);loop{match service_state(){"stopped"|"absent"=>return Ok(true),_=>{if Instant::now()>=deadline{return Err("Служба zapret не останавливается. Откройте «Настройки → Открыть service.bat» и выберите «Remove Services» или выполните sc stop zapret от администратора.".into())}std::thread::sleep(Duration::from_millis(250));}}}}
fn wait_engine_off(ms:u64)->bool{let deadline=Instant::now()+Duration::from_millis(ms);loop{if let Ok(s)=session::scope(){if s=="off"{return true}}if Instant::now()>=deadline{return false}std::thread::sleep(Duration::from_millis(250));}}
fn terminate_winws()->bool{let _=system("taskkill.exe").args(["/F","/IM","winws.exe","/IM","winws2.exe"]).output();wait_engine_off(5000)}
fn stop_engine()->R<()>{let scope=session::scope()?;if session::active()||scope=="managed"{session::stop()?;}else if scope=="off"{let _=session::stop();}if session::scope()?=="off"{return Ok(())}if stop_zapret_service()?&&wait_engine_off(8000){return Ok(())}if session::scope()?=="off"{return Ok(())}if terminate_winws(){return Ok(())}Err("Не удалось остановить winws. Закройте окно zapret вручную или удалите службу через «Настройки → Открыть service.bat» → «Remove Services».".into())}
#[tauri::command] async fn status(app:AppHandle)->R<Value>{tauri::async_runtime::spawn_blocking(move||{let sc=system("sc.exe").args(["query","zapret"]).output().map_err(err)?;let service=if sc.status.success(){if String::from_utf8_lossy(&sc.stdout).contains("RUNNING"){"Запущена"}else{"Обнаружена"}}else{"Не обнаружена"};let mut strategies=Vec::new();if let Ok(dir)=root(&app){for e in fs::read_dir(dir).map_err(err)?.flatten(){let n=e.file_name().to_string_lossy().to_string();if strategy_name(&n){strategies.push(n)}}}strategies.sort();Ok(json!({"service":service,"version":tag(&app),"strategies":strategies}))}).await.map_err(err)?}
fn strategy_name(s:&str)->bool{s.to_lowercase().starts_with("general")&&s.to_lowercase().ends_with(".bat")&&s.bytes().all(|c|c.is_ascii_alphanumeric()||b" ._()-".contains(&c))}
#[tauri::command] async fn start(app:AppHandle,name:String)->R<()>{tauri::async_runtime::spawn_blocking(move||->R<()>{if !strategy_name(&name){return Err("Недопустимая стратегия".into())}let dir=root(&app)?;if !dir.join(&name).is_file(){return Err("Файл стратегии не найден".into())}if stop_zapret_service()?{wait_engine_off(8000);}if !session::active()&&session::scope()?=="external"{terminate_winws();}session::launch(&dir,&name)}).await.map_err(err)?}
#[tauri::command] async fn stop()->R<()>{tauri::async_runtime::spawn_blocking(stop_engine).await.map_err(err)?}
#[tauri::command] async fn engine_live()->R<Value>{tauri::async_runtime::spawn_blocking(|| -> R<Value> {Ok(json!({"running":session::scope()? != "off","sessionActive":session::active()}))}).await.map_err(err)?}
#[tauri::command] fn engine_scope()->R<String>{session::scope()}
#[tauri::command] async fn flush_dns()->R<()>{tauri::async_runtime::spawn_blocking(||{let out=system("ipconfig.exe").arg("/flushdns").output().map_err(err)?;if out.status.success(){Ok(())}else{Err(format!("Windows не очистила DNS-кэш (код {}). Проверьте права клиента.",out.status.code().unwrap_or(-1)))}}).await.map_err(err)?}
#[tauri::command] async fn probe(site:String)->R<u64>{let url=match site.as_str(){"discord"=>"https://discord.com/","youtube"=>"https://www.youtube.com/","github"=>"https://github.com/",_=>return Err("Неизвестный сервис".into())};let c=reqwest::Client::builder().timeout(Duration::from_secs(8)).user_agent("Zapret-Control/1.0").build().map_err(err)?;let t=Instant::now();c.get(url).send().await.map_err(err)?.error_for_status().map_err(err)?;Ok(t.elapsed().as_millis() as u64)}
#[tauri::command] async fn update(app:AppHandle)->R<String>{tauri::async_runtime::spawn_blocking(move||{let _lock=UPDATE.try_lock().map_err(|_|"Проверка уже выполняется".to_string())?;let c=reqwest::blocking::Client::builder().timeout(Duration::from_secs(120)).user_agent("Zapret-Control/1.0").build().map_err(err)?;let rel:Value=c.get("https://api.github.com/repos/Flowseal/zapret-discord-youtube/releases/latest").send().map_err(err)?.error_for_status().map_err(err)?.json().map_err(err)?;let v=rel["tag_name"].as_str().filter(|s|valid(s)).ok_or("Некорректный тег релиза")?;if v==tag(&app)&&root(&app).is_ok(){return Ok(v.to_owned())}let asset=rel["assets"].as_array().ok_or("Нет файлов релиза")?.iter().find(|a|a["name"].as_str().is_some_and(|s|s.starts_with("zapret-discord-youtube")&&s.ends_with(".zip"))).ok_or("ZIP-пакет не найден")?;let url=asset["browser_download_url"].as_str().ok_or("Нет URL")?;if !url.to_lowercase().starts_with("https://github.com/flowseal/zapret-discord-youtube/releases/download/"){return Err("Неизвестный источник пакета".into())}let digest=asset["digest"].as_str().and_then(|d|d.strip_prefix("sha256:")).ok_or("Релиз без контрольной суммы GitHub")?;let mut buf=Vec::new();c.get(url).send().map_err(err)?.error_for_status().map_err(err)?.take(64*1024*1024+1).read_to_end(&mut buf).map_err(err)?;if buf.len()>64*1024*1024||format!("{:x}",Sha256::digest(&buf))!=digest{return Err("Проверка архива не пройдена".into())}let base=home(&app)?;let tmp=base.join(".staging");if tmp.exists(){fs::remove_dir_all(&tmp).map_err(err)?}fs::create_dir_all(&tmp).map_err(err)?;let mut z=zip::ZipArchive::new(io::Cursor::new(buf)).map_err(err)?;let mut total=0u64;for i in 0..z.len(){let mut f=z.by_index(i).map_err(err)?;let path=f.enclosed_name().ok_or("Небезопасный путь в архиве")?;if path.to_string_lossy().contains(':'){return Err("Недопустимое имя файла".into())}let out=tmp.join(path);if f.is_dir(){fs::create_dir_all(out).map_err(err)?;continue}total=total.checked_add(f.size()).ok_or("Размер архива")?;if total>256*1024*1024{return Err("Архив слишком большой".into())}fs::create_dir_all(out.parent().ok_or("Путь")?).map_err(err)?;io::copy(&mut f,&mut fs::File::create(out).map_err(err)?).map_err(err)?;}if !base.join(v).exists(){fs::rename(&tmp,base.join(v)).map_err(err)?}fs::write(base.join("current.new"),v).map_err(err)?;fs::rename(base.join("current.new"),base.join("current")).map_err(err)?;Ok(v.to_owned())}).await.map_err(err)?}
#[tauri::command] fn manager(app:AppHandle)->R<()>{let dir=root(&app)?;if !dir.join("service.bat").is_file(){return Err("В пакете нет service.bat".into())}system("cmd.exe").creation_flags(0x10).current_dir(dir).args(["/D","/C","call service.bat"]).spawn().map_err(err)?;Ok(())}
#[tauri::command]fn repository()->R<()>{system("rundll32.exe").args(["url.dll,FileProtocolHandler","https://github.com/Flowseal/zapret-discord-youtube"]).spawn().map_err(err)?;Ok(())}
#[tauri::command]fn shell_repo()->R<()>{system("rundll32.exe").args(["url.dll,FileProtocolHandler","https://github.com/dariusreal6-ui/nie-serwer-zapret"]).spawn().map_err(err)?;Ok(())}
fn journal_file(a:&AppHandle)->R<PathBuf>{Ok(home(a)?.join("journal.log"))}
#[tauri::command]fn journal_path(app:AppHandle)->R<String>{Ok(journal_file(&app)?.to_string_lossy().to_string())}
#[tauri::command]fn journal_append(app:AppHandle,line:String,keep:Option<u32>)->R<()>{use std::io::Write;let p=journal_file(&app)?;fs::create_dir_all(p.parent().ok_or("Нет папки журнала")?).map_err(err)?;let mut f=fs::OpenOptions::new().create(true).append(true).open(&p).map_err(err)?;for part in line.lines(){writeln!(f,"{part}").map_err(err)?}drop(f);let limit=keep.map(|k|k.clamp(10,10_000) as usize).unwrap_or(2000);if fs::metadata(&p).map(|m|m.len()>2_000_000).unwrap_or(false){journal_trim_lines(&p,limit)?}else{let all=fs::read_to_string(&p).map_err(err)?;if all.lines().count()>limit{journal_trim_lines(&p,limit)?}}Ok(())}
#[tauri::command]fn journal_trim(app:AppHandle,keep:u32)->R<()>{let p=journal_file(&app)?;if !p.exists(){return Ok(())}journal_trim_lines(&p,(keep.clamp(10,10_000)) as usize)}
fn journal_trim_lines(p:&PathBuf,limit:usize)->R<()>{let all=fs::read_to_string(p).map_err(err)?;let lines:Vec<&str>=all.lines().collect();if lines.len()<=limit{return Ok(())}let text=lines[lines.len()-limit..].join("\n")+"\n";fs::write(p,text).map_err(err)}
#[tauri::command]fn journal_read(app:AppHandle)->R<String>{let p=journal_file(&app)?;if !p.exists(){return Ok(String::new())}fs::read_to_string(p).map_err(err)}
#[tauri::command]fn journal_clear(app:AppHandle)->R<()>{let p=journal_file(&app)?;if p.exists(){fs::remove_file(p).map_err(err)?}Ok(())}
const SHELL_REPO:&str="dariusreal6-ui/nie-serwer-zapret";
fn ver_tuple(s:&str)->Option<(u64,u64,u64)>{let core=s.trim();let core=core.strip_prefix(|c:char|c=='v'||c=='V').unwrap_or(core);let core=core.split(|c:char|c=='-'||c=='+').next().unwrap_or("");let p:Vec<u64>=core.split('.').map(|x|x.parse::<u64>().ok()).collect::<Option<Vec<_>>>()?;if p.len()<3{return None}Some((p[0],p[1],p[2]))}
fn shell_release()->R<Value>{
    let c=reqwest::blocking::Client::builder().timeout(Duration::from_secs(20)).user_agent("Zapret-Control/1.0").build().map_err(err)?;
    let r=c.get(format!("https://api.github.com/repos/{}/releases/latest",SHELL_REPO)).header("Accept","application/vnd.github+json").send().map_err(|e|format!("Не удалось связаться с GitHub: {e}"))?;
    let code=r.status().as_u16();
    if code==404{return Err("Релизы оболочки недоступны (404). Проверьте, что репозиторий с обновлениями публичный.".into())}
    if code==403{return Err("GitHub временно ограничил число запросов. Попробуйте позже.".into())}
    let rel:Value=r.error_for_status().map_err(err)?.json().map_err(err)?;
    let tag=rel["tag_name"].as_str().ok_or("GitHub не вернул тег релиза")?;
    let latest=tag.trim_start_matches(|c:char|c=='v'||c=='V').to_string();
    let current=env!("CARGO_PKG_VERSION").to_string();
    let available=match(ver_tuple(&latest),ver_tuple(&current)){(Some(l),Some(cu))=>l>cu,_=>false};
    let asset=rel["assets"].as_array().and_then(|a|a.iter().find(|x|x["name"].as_str().is_some_and(|n|n.ends_with("-Windows-x64.zip"))));
    Ok(json!({"current":current,"latest":latest,"available":available,"url":asset.and_then(|a|a["browser_download_url"].as_str()),"digest":asset.and_then(|a|a["digest"].as_str()).and_then(|d|d.strip_prefix("sha256:")),"size":asset.and_then(|a|a["size"].as_u64()).unwrap_or(0)}))
}
#[tauri::command] fn shell_version()->String{env!("CARGO_PKG_VERSION").to_string()}
#[tauri::command] async fn shell_check()->R<Value>{tauri::async_runtime::spawn_blocking(shell_release).await.map_err(err)?}
#[tauri::command] async fn shell_install(app:AppHandle)->R<String>{tauri::async_runtime::spawn_blocking(move||->R<String>{
    let info=shell_release()?;
    if info["available"].as_bool()!=Some(true){return Err("Установлена последняя версия клиента.".into())}
    let latest=info["latest"].as_str().unwrap_or("new").to_string();
    let url=info["url"].as_str().ok_or("В релизе нет ZIP для Windows x64")?.to_string();
    if !url.starts_with(&format!("https://github.com/{}/releases/download/",SHELL_REPO)){return Err("Неизвестный источник обновления".into())}
    let digest=info["digest"].as_str().ok_or("В релизе нет контрольной суммы GitHub")?.to_string();
    let c=reqwest::blocking::Client::builder().timeout(Duration::from_secs(300)).user_agent("Zapret-Control/1.0").build().map_err(err)?;
    let mut buf=Vec::new();
    c.get(&url).send().map_err(err)?.error_for_status().map_err(err)?.take(64*1024*1024+1).read_to_end(&mut buf).map_err(err)?;
    if buf.len()>64*1024*1024||format!("{:x}",Sha256::digest(&buf))!=digest{return Err("Контрольная сумма обновления не совпала.".into())}
    let mut z=zip::ZipArchive::new(io::Cursor::new(buf)).map_err(err)?;
    let mut exe:Option<Vec<u8>>=None;
    for i in 0..z.len(){let mut f=z.by_index(i).map_err(err)?;let name=f.enclosed_name().ok_or("Небезопасный путь в архиве")?.to_string_lossy().to_string();if name.eq_ignore_ascii_case("Nie serwer zapret.exe"){if f.size()>64*1024*1024{return Err("EXE в архиве слишком большой".into())}let mut b=Vec::new();f.read_to_end(&mut b).map_err(err)?;exe=Some(b);break}}
    let exe=exe.ok_or("В архиве обновления нет файла приложения")?;
    let current=std::env::current_exe().map_err(err)?;
    let saved=home(&app)?.join("shell");fs::create_dir_all(&saved).map_err(err)?;
    let staged=saved.join(format!("Nie-serwer-zapret-{}.exe",latest));
    fs::write(&staged,&exe).map_err(err)?;
    let _=stop_engine();
    let mut old_name=current.as_os_str().to_os_string();old_name.push(".old");let old=PathBuf::from(old_name);
    if old.exists(){let _=fs::remove_file(&old);}
    if fs::rename(&current,&old).is_err(){let _=fs::remove_file(&staged);return Err("Не удалось заменить EXE: папка с приложением защищена от записи. Скачайте ZIP из релиза и замените файл вручную.".into())}
    if let Err(e)=fs::copy(&staged,&current){let _=fs::rename(&old,&current);let _=fs::remove_file(&staged);return Err(format!("Не удалось записать новую версию: {e}"))}
    let _=fs::remove_file(&staged);
    if let Err(e)=Command::new(&current).spawn(){let _=fs::rename(&old,&current);return Err(format!("Не удалось перезапустить приложение: {e}"))}
    app.exit(0);
    Ok(format!("Обновление {latest} установлено, приложение перезапускается."))
}).await.map_err(err)?}
fn main(){tauri::Builder::default().setup(|app|{let show=MenuItem::with_id(app,"show","Открыть панель",true,None::<&str>)?;let tune=MenuItem::with_id(app,"tune","Подобрать конфиг",true,None::<&str>)?;let last=MenuItem::with_id(app,"last","Запустить прошлый",true,None::<&str>)?;let exit=MenuItem::with_id(app,"exit","Выход",true,None::<&str>)?;let menu=Menu::with_items(app,&[&show,&tune,&last,&exit])?;let icon=app.default_window_icon().expect("Missing application icon").clone();TrayIconBuilder::new().icon(icon).tooltip("Nie serwer zapret").menu(&menu).on_menu_event(|a,e|match e.id.as_ref(){"exit"=>a.exit(0),"show"=>{if let Some(w)=a.get_webview_window("main"){let _=w.show();let _=w.unminimize();let _=w.set_focus();}},"tune"|"last"=>{let id=e.id.as_ref();if let Some(w)=a.get_webview_window("main"){let _=w.show();let _=w.unminimize();let _=w.set_focus();let _=w.eval(&format!("window.__trayAction&&window.__trayAction('{id}')"));}let _=a.emit("tray-action",id);},_=>{}}).build(app)?;Ok(())}).on_window_event(|w,e|{if let tauri::WindowEvent::CloseRequested{api,..}=e{api.prevent_close();let _=w.hide();}}).invoke_handler(tauri::generate_handler![status,start,stop,probe,update,repository,manager,engine_scope,engine_live,flush_dns,shell_version,shell_check,shell_install,shell_repo,journal_path,journal_append,journal_read,journal_clear,journal_trim]).run(tauri::generate_context!()).expect("Tauri runtime failed");}
