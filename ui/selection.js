'use strict';
const eyeSrc={martwy:'images/eye.jpg',classic:'images/eye-classic.png',dark:'images/eye-dark.png'};
function setEye(name){const want=eyeSrc[name]||eyeSrc.martwy;document.querySelectorAll('img.eye-icon').forEach(i=>{if(!(i.getAttribute('src')||'').endsWith(want))i.src=want})}
function applyTheme(value){const name=themeOrder.includes(value)?value:'martwy';document.documentElement.dataset.theme=name;$('theme').value=name;put('theme',name);setEye(name);render()}
(function(){let v=get('theme',null);if(get('themeScheme','0')!=='1'){v=v==='iris'?'martwy':v==='dark'?'classic':v;put('themeScheme','1');if(v)put('theme',v)}applyTheme(v||'martwy')})();
$('theme').onchange=e=>applyTheme(e.target.value);
const pause=ms=>new Promise(resolve=>setTimeout(resolve,ms));
let cancelTune=false;
function tuneNote(s){$('smart-note').textContent=s}
function assertContinuing(){if(cancelTune)throw new Error('Подбор отменён.')}
async function launchCandidate(name){
  if(await invoke('engine_scope')!=='off')throw new Error('Обнаружен работающий ЗАПРЕТ. Подбор прерван, чтобы не смешивать результаты.');
  await invoke('start',{name});
  try { for(let i=0;i<30;i++){
    await pause(600);
    const scope=await invoke('engine_scope');
    assertContinuing();if(scope==='managed')return;
    if(scope!=='off')throw new Error('Обнаружен сторонний процесс или недостаточно прав для проверки пути.');
  }
  const timeout=new Error('Нет запуска winws за время ожидания.');timeout.skip=true;throw timeout;
  } catch(e){await stopTrial();throw e}
}
async function waitOff(){
  for(let i=0;i<40;i++){
    try{const live=await invoke('engine_live');if(!live.running&&!live.sessionActive)return true}catch(e){}
    await pause(250);
  }
  return false;
}
async function stopTrial(){
  let last=null;
  for(let i=0;i<4;i++){
    try{await invoke('stop')}catch(e){last=e}
    try{const live=await invoke('engine_live');if(!live.running&&!live.sessionActive)return}catch(e){last=e}
    await pause(350);
  }
  throw last||new Error('Не удалось остановить тестовый запуск.');
}
async function tune(){
  if(tuning||busy||changing||checking){toast('Дождитесь завершения текущей операции');return}
  tuning=true;cancelTune=false;
  const original=strategy,oldLat=lat.slice(),wasOn=on;let trial=false,applied=false,started=false;
  $('smart-run').textContent='Отменить';render();
  try{
    if(native)await sync();
    if(!choices.length)throw new Error('Сначала установите пакет в настройках.');
    if(native){
      const live=await invoke('engine_live');
      if(live.running||live.sessionActive){
        tuneNote('Останавливаем текущий ЗАПРЕТ…');
        await invoke('stop');
        if(!(await waitOff()))throw new Error('Текущий движок не остановился. Закройте окно zapret вручную и повторите подбор.');
        await sync();
      }
    }
    const candidates=[...new Set([...(choices.includes(strategy)?[strategy]:[]),...choices])];
    let best=null;
    for(const [i,name] of candidates.entries()){
      assertContinuing();tuneNote(`${native?'Проверка':'Демо'} ${i+1}/${candidates.length} · ${name}`);
      if(native){try{await launchCandidate(name)}catch(e){if(!e.skip)throw e;event('WARN',name+': профиль пропущен, сеанс закрыт.');continue}trial=true;started=true;await pause(800);assertContinuing()}
      let times;
      if(native){times=await Promise.all(sites.map(s=>invoke('probe',{site:s.toLowerCase()}).catch(()=>false)));if(await invoke('engine_scope')!=='managed')throw new Error('Процесс изменился во время проверки. Результат не принят.');}
      else{await pause(550);times=name.includes('ALT2')?[43,29,32]:name.includes('ALT')?[64,57,56]:[false,false,37]}
      assertContinuing();const score=times.filter(t=>typeof t==='number').length;
      const mean=score?times.reduce((sum,t)=>sum+(typeof t==='number'?t:0),0)/score:Infinity;
      event('INFO',`${native?'Подбор':'Демо-подбор'}: ${name} — ${score}/${sites.length}${score?', среднее '+Math.round(mean)+' мс':''}.`);
      if(!best||score>best.score||(score===best.score&&mean<best.mean))best={name,score,mean,times};
      if(trial){await stopTrial();trial=false}
    }
    assertContinuing();if(!best||!best.score)throw new Error('Ни один сервис не ответил. Выбор конфига не изменён.');
    if(native&&!trial){await launchCandidate(best.name);trial=true;await pause(800);assertContinuing()}
    strategy=best.name;on=true;lat=best.times;put('strategy',strategy);lastGood=strategy;put('lastGood',strategy);if(!native)put('on','1');applied=true;
    const message=`${native?'Выбрана':'Демо: выбрана'} ${strategy} · доступны ${best.score} из ${sites.length} · ${Math.round(best.mean)} мс в среднем`;
    tuneNote(message);event('SUCCESS',message);
  }catch(e){
    let message=e.message||String(e);
    if(native&&!applied&&trial){try{await stopTrial()}catch(cleanup){message+=' '+String(cleanup)}}
    strategy=original;lat=native&&started?[null,null,null]:oldLat;if(!native)on=wasOn;
    tuneNote(message);event('WARN',message);
  }finally{
    if(native){try{await sync()}catch(e){toast(String(e))}}
    tuning=false;cancelTune=false;$('smart-run').disabled=false;$('smart-run').innerHTML=icon('radar')+' Подобрать автоматически';render();
  }
}
$('smart-run').onclick=()=>{
  if(tuning){cancelTune=true;$('smart-run').disabled=true;tuneNote('Отмена после текущей проверки…');return}
  if(checking||changing||busy){toast('Дождитесь завершения текущей операции');return}
  if(!native){tune();return}
  if(!choices.length){go(1);toast('Установите пакет перед подбором');return}
  modal('<h2>Подобрать конфиг?</h2><p>Клиент по очереди запустит конфиги установленного пакета и проверит Discord, YouTube и GitHub. При равной доступности останется профиль с меньшей средней HTTPS-задержкой.</p><p>Работающий ЗАПРЕТ или служба zapret будут остановлены автоматически перед началом проверки.</p><button class="primary" id="begin-tune">Начать проверку</button>');
  $('begin-tune').onclick=()=>{$('dialog').close();tune()};
};
