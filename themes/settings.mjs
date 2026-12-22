import fs from 'node:fs';
import {resolve,join} from 'node:path';
import {randomUUID} from 'node:crypto';
import {isDeepStrictEqual as equal} from 'node:util';
import {apply,restore,status} from './edits.mjs';

// paths: { code, terminal, css }. selected picks the apps to change. Once the
// theme is applied, the saved selection is used until it is restored, and an
// explicit choice of other apps is an error.
export function manage(action,paths,backup,selected=Object.keys(paths),explicit=false) {
  const read = path => fs.readFileSync(path,'utf8');
  const statePath=join(backup,'settings-state.json');
  const state=fs.existsSync(statePath)?JSON.parse(read(statePath)):{phase:'initial'};
  const active=['applied','pending'].includes(state.phase);
  if(active && explicit && !equal([...state.keys].sort(),[...selected].sort())) {
    throw Error('The theme is applied to '+state.keys.join(', ')+'. Run Restore without -App before choosing other apps.');
  }
  const keys=active ? state.keys : selected;
  const current=Object.fromEntries(keys.map(k=>{
    // An uninstalled app should not prevent the other apps from being restored.
    // Keep Apply strict so all requested settings still have a valid backup.
    try { return [k,read(paths[k])]; }
    catch(error) {
      if(error.code==='ENOENT' && ['Restore','Status','RefreshCSS'].includes(action))
        return [k,null];
      throw error;
    }
  }));
  const flags=()=>Object.fromEntries(keys.map(k=>[k,current[k]!==null && status(k,read(paths[k]))]));
  const put=(path,value,previous)=>{
    if(previous!==undefined && read(path)!==previous) throw Error('Concurrent edit detected: '+path);
    if(value===previous) return;
    const tmp=path+'.'+randomUUID()+'.tmp';
    fs.writeFileSync(tmp,value,{flag:'wx'});
    try {
      if(previous!==undefined && read(path)!==previous) throw Error('Concurrent edit detected: '+path);
      fs.renameSync(tmp,path);
    } finally {
      if(fs.existsSync(tmp)) fs.unlinkSync(tmp);
    }
  };
  const save=phase=>{
    state.phase=phase;
    put(statePath,JSON.stringify(state,null,2));
  };
  if(action==='Status') return {phase:state.phase,...flags()};
  const file=(key,suffix)=>join(backup,state.snapshot,key+'.'+suffix);
  if(action==='RefreshCSS') {
    if(state.phase!=='applied' || !keys.includes('css')) throw Error('Apply the theme before RefreshCSS.');
    if(current.css===null) throw Error('Vencord QuickCSS is missing.');
    const before=read(file('css','before')), after=read(file('css','after'));
    const next=apply('css',before);
    const owned=/\/\* BEGIN 4equest\.quixotic-night \*\/[\s\S]*?\/\* END 4equest\.quixotic-night \*\//;
    const oldBlock=after.match(owned)?.[0], nextBlock=next.match(owned)?.[0];
    if(!oldBlock || !nextBlock || !status('css',current.css) || !current.css.includes(oldBlock)) {
      throw Error('The managed CSS was modified externally. No changes made.');
    }
    const updated=current.css.replace(oldBlock,()=>nextBlock);
    put(paths.css,updated,current.css);
    try { put(file('css','after'),next,after); }
    catch(error){ put(paths.css,current.css,updated); throw error; }
    return {phase:state.phase,...flags()};
  }
  if(action==='Backup'||action==='Apply') {
    if(state.phase==='applied') {
      const applied=flags();
      if(action==='Apply' && !Object.values(applied).every(Boolean)) {
        throw Error('An active Quixotic setting was changed. Restore before applying again.');
      }
      return {phase:state.phase,...applied};
    }
    if(state.phase==='pending') throw Error('Previous application interrupted. Run Restore first.');
    const target=Object.fromEntries(keys.map(k=>[k,apply(k,current[k])]));
    if(state.phase!=='staged'||!equal(state.keys,keys)||keys.some(k=>read(file(k,'before'))!==current[k]||read(file(k,'after'))!==target[k])) {
      state.keys=keys;
      state.snapshot=new Date().toISOString().replaceAll(':','-')+'-'+randomUUID().slice(0,8);
      fs.mkdirSync(join(backup,state.snapshot),{recursive:true});
      for(const k of keys) {
        fs.writeFileSync(file(k,'before'),current[k],{flag:'wx'});
        fs.writeFileSync(file(k,'after'),target[k],{flag:'wx'});
      }
      save('staged');
    }
    if(action==='Apply') {
      save('pending');
      for(const k of keys) put(paths[k],target[k],current[k]);
      save('applied');
    }
  } else if(action==='Restore') {
    if(['applied','pending'].includes(state.phase)) {
      const present=keys.filter(k=>current[k]!==null);
      const target=Object.fromEntries(present.map(k=>[k,restore(k,read(file(k,'before')),read(file(k,'after')),current[k])]));
      for(const k of present) put(paths[k],target[k],current[k]);
      save('restored');
    }
  } else throw Error('Invalid action');
  return {phase:state.phase,...flags()};
}

if(process.argv[1] && resolve(process.argv[1])===import.meta.filename) {
  const [action,backup,code,terminal,css,selected,explicit]=process.argv.slice(2);
  try {
    console.log(JSON.stringify(manage(action,{code,terminal,css},backup,selected.split(',').filter(Boolean),explicit==='explicit')));
  } catch(error) {
    console.error(error.message);
    process.exitCode=1;
  }
}
