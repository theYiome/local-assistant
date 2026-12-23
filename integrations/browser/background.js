/* Fixed browser operations only. Never execute code supplied by a model/page. */
const api = globalThis.browser ?? globalThis.chrome;
let port;
function hello() { port?.postMessage({type:"hello",browser:globalThis.browser ? "Firefox":"Chromium"}); }
api.action.onClicked.addListener(() => {
  if (port) { hello(); return; }
  port = api.runtime.connectNative("com.yiome.local_assistant");
  port.onDisconnect.addListener(() => { port = undefined; });
  port.onMessage.addListener(async message => {
    if (message.type === "ready") { hello(); return; }
    if (!message.id) return;
    const response = {id:message.id};
    try {
      if (Date.now() > message.expires) throw new Error("Browser request expired before execution.");
      const {tool_id:tool, arguments:a} = message.call;
      const tabs = await api.tabs.query({});
      let tab;
      if (a.tab_handle) {
        const [id, stamp] = a.tab_handle.split(":");
        tab = tabs.find(t => t.id === Number(id));
        if (!tab || String(tab.url ?? "") !== decodeURIComponent(stamp ?? "")) throw new Error("Tab navigated or closed; capture it again.");
      } else tab = tabs.find(t => t.active && t.lastAccessed === Math.max(...tabs.filter(t => t.active).map(t => t.lastAccessed ?? 0))) ?? tabs.find(t=>t.active);
      const describe = t => ({tab_handle:`${t.id}:${encodeURIComponent(t.url ?? "")}`,title:t.title ?? "",url:t.url ?? "",active:t.active});
      if (tool === "browser.tabs.list") response.data = {tabs:tabs.slice(0,50).map(describe)};
      else if (tool === "browser.tab.current") { if (!tab) throw new Error("No active tab."); response.data=describe(tab); }
      else if (tool === "browser.tab.focus") { await api.tabs.update(tab.id,{active:true});await api.windows.update(tab.windowId,{focused:true});response.data=describe(tab); }
      else if (tool === "browser.tab.open") { const u=new URL(a.url);if(!["https:","http:"].includes(u.protocol)||u.username||u.password)throw new Error("Only HTTP(S) URLs without credentials.");response.data=describe(await api.tabs.create({url:u.href})); }
      else if (tool === "browser.tab.close") {await api.tabs.remove(tab.id);response.data={closed:true};}
      else if (tool === "browser.page.read" || tool === "browser.page.find") {
        if(!tab || !/^https?:/.test(tab.url ?? ""))throw new Error("This browser page cannot be read.");
        const frames=await api.scripting.executeScript({target:{tabId:tab.id},func:() => {
          const selected=window.getSelection()?.toString() ?? "";
          const article=document.querySelector("article,main,[role=main]") ?? document.body;
          return {text:(selected || article?.innerText || "").slice(0,16000),selection:!!selected,title:document.title,url:location.href};
        }});
        const content=frames[0]?.result;
        if(!content)throw new Error("Page access is not authorized. Click the extension on this page.");
        const query=(a.query ?? "").toLowerCase();let paragraphs=content.text.split(/\n\s*\n|\n/).filter(x=>x.trim().length>10);
        if(query)paragraphs=paragraphs.map((p,i)=>({p,i,score:query.split(/\s+/).filter(w=>w.length>2&&p.toLowerCase().includes(w)).length})).sort((x,y)=>y.score-x.score||x.i-y.i).map(x=>x.p);
        response.data={...describe(tab),text:paragraphs.join("\n").slice(0,4000),selection:content.selection,truncated:true};
      } else if(tool === "browser.media.control") {
        const operations=["play","pause"];if(!operations.includes(a.operation))throw new Error("Unsupported media operation.");
        const result=await api.scripting.executeScript({target:{tabId:tab.id},func:async operation=>{const elements=[...document.querySelectorAll("audio,video")];if(elements.length!==1)throw new Error("No single media element found.");const el=elements[0];if(operation==="pause")el.pause();else await el.play();return {paused:el.paused,title:document.title};},args:[a.operation]});response.data=result[0]?.result;
      } else throw new Error("Unregistered browser operation.");
      response.ok=true;
    } catch(e) {response.ok=false;response.error=String(e.message ?? e);}
    if(Date.now() <= message.expires)port?.postMessage(response);
  });
  hello();
});
setInterval(hello,2000);
