// Outside an extension, such as when the file is opened directly, use English.
const extension = globalThis.chrome?.i18n;
const language = extension?.getUILanguage() ?? "en";
document.documentElement.lang = language;
document.title = extension?.getMessage("title") || document.title;
const clock = document.querySelector("#clock");
const date = document.querySelector("#date");
const weekday = document.querySelector("#weekday");
const elapsed = document.querySelector("#elapsed");
const pair = n => String(n).padStart(2,"0");
let timer;
function tick() {
  clearTimeout(timer);
  const now = new Date();
  clock.textContent = pair(now.getHours()) + ":" + pair(now.getMinutes());
  clock.dateTime = clock.textContent;
  date.dateTime = [now.getFullYear(), pair(now.getMonth()+1), pair(now.getDate())].join("-");
  date.textContent = date.dateTime.replaceAll("-", " / ");
  weekday.textContent = now.toLocaleDateString(language,{weekday:"long"});
  elapsed.style.width = (now.getHours()*60 + now.getMinutes()) / 14.4 + "%";
  if (!document.hidden) timer = setTimeout(tick, 60000 - Date.now() % 60000);
}
document.addEventListener("visibilitychange",tick);
tick();
