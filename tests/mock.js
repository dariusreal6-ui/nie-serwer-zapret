// Isolate regression tests from visitor preferences, log history and external APIs.
const memory=new Map();Object.defineProperty(window,'localStorage',{value:{getItem:k=>memory.has(k)?memory.get(k):null,setItem:(k,v)=>memory.set(k,String(v))}});
window.fetch=async()=>({ok:true,json:async()=>({tag_name:'test-release'})});
