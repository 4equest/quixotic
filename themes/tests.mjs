import test from 'node:test';
import assert from 'node:assert/strict';
import {apply,restore,status,parse,scheme,name} from './edits.mjs';
import {readFileSync} from 'node:fs';
import fs from 'node:fs';
import {resolve,join} from 'node:path';
import {tmpdir} from 'node:os';
import {manage} from './settings.mjs';

const code='\ufeff{\r\n    // keep the icon pack\r\n    "workbench.iconTheme":"material-icon-theme",\r\n    "workbench.colorCustomizations":{"terminal.background":"#00000000"},\r\n}';
const terminal=JSON.stringify({
  profiles:{defaults:{colorScheme:'old',opacity:80,useAcrylic:true,font:{face:'HackGen Console NF'}},
    list:[{guid:'1',colorScheme:'old'},{guid:'2',colorScheme:'custom'},{guid:'3'}]},
  schemes:[{name:'old'},{name:'custom'}],
});
const css='/* 既存 */\n.chat { display: grid; }\n';

test('removal of Vencord does not block VS Code and Terminal restore or recreate QuickCSS',()=>{
  const tmp=fs.realpathSync(tmpdir());
  const fixture=fs.mkdtempSync(join(tmp,'theme-restore-'));
  try {
    const backup=join(fixture,'backup');
    const paths={code:join(fixture,'settings.json'),terminal:join(fixture,'terminal.json'),css:join(fixture,'quickCss.css')};
    for(const [k,v] of Object.entries({code,terminal,css})) fs.writeFileSync(paths[k],v);
    assert.equal(manage('Apply',paths,backup).phase,'applied');
    fs.unlinkSync(paths.css);
    assert.equal(manage('Status',paths,backup).css,false);
    assert.equal(manage('Restore',paths,backup).phase,'restored');
    assert.equal(readFileSync(paths.code,'utf8'),code);
    assert.equal(readFileSync(paths.terminal,'utf8'),terminal);
    assert.equal(fs.existsSync(paths.css),false);
    assert.throws(()=>manage('Apply',paths,backup),/ENOENT/);
  } finally {
    if(resolve(fixture,'..')===tmp) fs.rmSync(fixture,{recursive:true,force:true});
  }
});

for(const [kind,original] of Object.entries({code,terminal,css})) {
  test(kind+' idempotence and byte-exact restore',()=>{
    const next=apply(kind,original);
    assert.equal(status(kind,next),true);
    assert.equal(apply(kind,next),next);
    assert.equal(restore(kind,original,next,next),original);
  });
}

test('keep JSONC, terminal transparency, icon theme and later settings',()=>{
  const next=apply('code',code);
  assert.ok(next.startsWith('\ufeff'));
  assert.ok(next.includes('// keep the icon pack'));
  assert.deepEqual(parse(next),{...parse(code),'workbench.colorTheme':name});
  const restored=restore('code',code,next,next+'\n// later customization');
  assert.ok(restored.includes('// later customization'));
  assert.deepEqual(parse(restored),parse(code));
  const user=next.replace(name,'User theme');
  assert.equal(restore('code',code,next,user),user);
});

test('reject duplicate VS Code theme keys before changing any app',()=>{
  const tmp=fs.realpathSync(tmpdir());
  const fixture=fs.mkdtempSync(join(tmp,'theme-duplicate-'));
  try {
    const backup=join(fixture,'backup');
    const paths={code:join(fixture,'settings.json'),terminal:join(fixture,'terminal.json'),css:join(fixture,'quickCss.css')};
    const repeated='\ufeff{"workbench.colorTheme":"one",// note\n"workbench.colorTheme":"two",}';
    const original={code:repeated,terminal,css};
    for(const [k,v] of Object.entries(original)) fs.writeFileSync(paths[k],v);
    assert.throws(()=>manage('Apply',paths,backup),/Duplicate workbench\.colorTheme/);
    assert.equal(fs.existsSync(backup),false);
    for(const [k,v] of Object.entries(original)) assert.equal(readFileSync(paths[k],'utf8'),v);
    const ambiguous=repeated.replace('"two"',JSON.stringify(name)).replace('colorTheme','color\\u0054heme');
    assert.throws(()=>apply('code',ambiguous),/Duplicate/);
    assert.equal(status('code',ambiguous),false);
    const nested='{"workbench.colorTheme":"one","nested":{"workbench.colorTheme":"two"}}';
    fs.writeFileSync(paths.code,nested);
    assert.equal(manage('Apply',paths,backup).code,true);
    assert.equal(parse(readFileSync(paths.code,'utf8')).nested['workbench.colorTheme'],'two');
    fs.writeFileSync(paths.code,ambiguous);
    assert.equal(manage('Restore',paths,backup).phase,'restored');
    assert.equal(readFileSync(paths.code,'utf8'),ambiguous);
    assert.equal(readFileSync(paths.terminal,'utf8'),terminal);
    assert.equal(readFileSync(paths.css,'utf8'),css);
  } finally {
    if(resolve(fixture,'..')===tmp) fs.rmSync(fixture,{recursive:true,force:true});
  }
});

test('reject duplicate Terminal theme keys only on the settings paths we manage',()=>{
  const duplicates=[
    '{"profiles":{"defaults":{"colorScheme":"x","colorScheme":"y"}}}',
    '{"profiles":{"defaults":{"colorScheme":"x"}},"profiles":{}}',
    '{"profiles":{"defaults":{},"defaults":{}}}',
    '{"profiles":{"list":[],"list":[]}}',
    '{"profiles":{"list":[{"guid":"1","colorScheme":"x","colorScheme":"y"}]}}',
    '{"profiles":{"list":[{"guid":"1","guid":"2"}]}}',
    '{"profiles":{"defaults":{"colorScheme":"old"},"list":[{"guid":"1","colorScheme":"custom"},{"guid":"1","colorScheme":"old"}]}}',
    '{"profiles":{"defaults":{"colorScheme":{"dark":"x","dark":"y"}}}}',
    '{"schemes":[],"schemes":[]}',
    '{"schemes":[{"name":"x","name":"y"}]}',
    JSON.stringify({schemes:[scheme,scheme]}),
    '\ufeff{"profiles":{"defaults":{"colorScheme":"x", // note\r\n"color\\u0053cheme":"y",},},}',
  ];
  for(const source of duplicates) {
    assert.throws(()=>apply('terminal',source),/Duplicate Windows Terminal/);
  }
  const distinct='{"profiles":{"defaults":{"colorScheme":"x"},"list":[{"guid":"1","colorScheme":"x"},{"guid":"2","colorScheme":"y"}]},"custom":{"colorScheme":"other"}}';
  const active=apply('terminal',distinct);
  assert.equal(status('terminal',active),true);
  assert.equal(parse(active).custom.colorScheme,'other');
  assert.equal(restore('terminal',distinct,active,active),distinct);
});

test('ambiguous Terminal settings block all writes on Apply and only Terminal on Restore',()=>{
  const tmp=fs.realpathSync(tmpdir());
  const fixture=fs.mkdtempSync(join(tmp,'theme-terminal-duplicate-'));
  try {
    const backup=join(fixture,'backup');
    const paths={code:join(fixture,'settings.json'),terminal:join(fixture,'terminal.json'),css:join(fixture,'quickCss.css')};
    const repeated=apply('terminal',terminal).replace(/"colorScheme"\s*:/,'"colorScheme":"user","colorScheme":');
    assert.equal(parse(repeated).profiles.defaults.colorScheme,name);
    const original={code,terminal:repeated,css};
    for(const [k,v] of Object.entries(original)) fs.writeFileSync(paths[k],v);
    assert.throws(()=>manage('Apply',paths,backup),/Duplicate Windows Terminal/);
    assert.equal(fs.existsSync(backup),false);
    for(const [k,v] of Object.entries(original)) assert.equal(readFileSync(paths[k],'utf8'),v);
    fs.writeFileSync(paths.terminal,terminal);
    assert.equal(manage('Apply',paths,backup).terminal,true);
    fs.writeFileSync(paths.terminal,repeated);
    assert.equal(manage('Status',paths,backup).terminal,false);
    assert.deepEqual(manage('Restore',paths,backup),{phase:'restored',code:false,terminal:false,css:false});
    for(const [k,v] of Object.entries(original)) assert.equal(readFileSync(paths[k],'utf8'),v);
  } finally {
    if(resolve(fixture,'..')===tmp) fs.rmSync(fixture,{recursive:true,force:true});
  }
});

test('Terminal rejects GUID duplicates with different letter case and skips ambiguous restore',()=>{
  const guid='{AAAAAAAA-ABCD-467A-8ABC-AAAAAAAAAAAA}';
  const before=JSON.stringify({profiles:{defaults:{colorScheme:'old'},list:[{guid,colorScheme:'old'}]}});
  const after=apply('terminal',before);
  const edited=parse(after);
  edited.profiles.list.push({guid:guid.toLowerCase(),colorScheme:'custom'});
  const ambiguous=JSON.stringify(edited);
  assert.throws(()=>apply('terminal',ambiguous),/Duplicate Windows Terminal/);
  assert.equal(status('terminal',ambiguous),false);
  assert.equal(restore('terminal',before,after,ambiguous),ambiguous);
});

test('Terminal restores by GUID across case changes while preserving user edits and ordering',()=>{
  const guid='{AAAAAAAA-ABCD-467A-8ABC-AAAAAAAAAAAA}';
  const other='{BBBBBBBB-ABCD-467A-8ABC-AAAAAAAAAAAA}';
  const before=JSON.stringify({profiles:{defaults:{colorScheme:'old'},list:[
    {guid,colorScheme:'old'},{guid:other,colorScheme:'old'},
  ]}});
  const after=apply('terminal',before);
  const edited=parse(after);
  edited.profiles.list.reverse();
  for (const profile of edited.profiles.list) profile.guid=profile.guid.toLowerCase();
  edited.profiles.list[0].colorScheme='custom';
  const result=parse(restore('terminal',before,after,JSON.stringify(edited)));
  assert.deepEqual(result,{profiles:{defaults:{colorScheme:'old'},list:[
    {guid:other.toLowerCase(),colorScheme:'custom'},
    {guid:guid.toLowerCase(),colorScheme:'old'},
  ]}});
});

test('only inherited scheme and matching explicit profile values change',()=>{
  const next=apply('terminal',terminal);
  const data=parse(next);
  assert.deepEqual(data.profiles.defaults,{...parse(terminal).profiles.defaults,colorScheme:name});
  assert.deepEqual(data.profiles.list.map(p=>p.colorScheme),[name,'custom',undefined]);
  assert.deepEqual(data.schemes.at(-1),scheme);
  data.profiles.list.reverse();
  data.profiles.list[0].colorScheme='another';
  data.profiles.defaults.opacity=65;
  const result=parse(restore('terminal',terminal,next,JSON.stringify(data)));
  assert.equal(result.profiles.defaults.opacity,65);
  assert.deepEqual(result.profiles.list.map(p=>p.colorScheme),['another','custom','old']);
  assert.deepEqual(result.schemes,parse(terminal).schemes);
});

const partialTerminal=[
  {},
  {schemes:[]},
  {profiles:{list:[{guid:'1',colorScheme:'own'}]},schemes:[]},
  {profiles:{defaults:{colorScheme:'old'}},schemes:[]},
  {profiles:{defaults:{colorScheme:'old'},list:[{guid:'1',colorScheme:'old'}]}},
];

test('Terminal accepts omitted profiles, defaults, list and schemes without adding unused keys',()=>{
  for(const cfg of partialTerminal) {
    const before=JSON.stringify(cfg), next=apply('terminal',before);
    assert.equal(status('terminal',before),false);
    assert.equal(status('terminal',next),true);
    assert.deepEqual(parse(next).profiles.list?.map(p=>p.guid),cfg.profiles?.list?.map(p=>p.guid));
    assert.equal(apply('terminal',next),next);
    assert.equal(restore('terminal',before,next,next),before);
    const later={...parse(next),copyOnSelect:true};
    const out=restore('terminal',before,next,JSON.stringify(later));
    assert.deepEqual(parse(out),{...cfg,copyOnSelect:true});
  }
});

test('a Terminal reset does not block VS Code or Vencord restore or recreate deleted options',()=>{
  const tmp=fs.realpathSync(tmpdir());
  const fixture=fs.mkdtempSync(join(tmp,'theme-terminal-'));
  try {
    const backup=join(fixture,'backup');
    const paths={code:join(fixture,'settings.json'),terminal:join(fixture,'terminal.json'),css:join(fixture,'quickCss.css')};
    for(const cfg of partialTerminal) {
      for(const [k,v] of Object.entries({code,terminal,css})) fs.writeFileSync(paths[k],v);
      assert.equal(manage('Apply',paths,backup).phase,'applied');
      const reset='\ufeff// reset\r\n'+JSON.stringify(cfg);
      fs.writeFileSync(paths.terminal,reset);
      assert.equal(manage('Status',paths,backup).terminal,false);
      assert.deepEqual(manage('Restore',paths,backup),{phase:'restored',code:false,terminal:false,css:false});
      assert.equal(readFileSync(paths.terminal,'utf8'),reset);
      assert.equal(readFileSync(paths.code,'utf8'),code);
      assert.equal(readFileSync(paths.css,'utf8'),css);
    }
  } finally {
    if(resolve(fixture,'..')===tmp) fs.rmSync(fixture,{recursive:true,force:true});
  }
});

test('Terminal partial restore preserves comments and JSONC trailing commas',()=>{
  const before='{}', after=apply('terminal',before);
  const live='\ufeff{"profiles":{"defaults":{// note\r\n"colorScheme":"'+name+'",},},}';
  const out=restore('terminal',before,after,live);
  assert.ok(out.startsWith('\ufeff') && out.includes('// note'));
  assert.deepEqual(parse(out),{profiles:{defaults:{}}});
  const profile=JSON.stringify({profiles:{list:[{guid:'user',colorScheme:name}]},schemes:[scheme]});
  assert.equal(restore('terminal',before,after,profile),profile);
});

test('retain a later Vencord rule, reject a malformed ownership marker',()=>{
  const next=apply('css',css);
  const out=restore('css',css,next,next+'\n.foo { color: red; }');
  assert.ok(out.includes('.foo') && out.includes('.chat'));
  assert.ok(!out.includes('BEGIN 4equest'));
  assert.throws(()=>apply('css',next.replace('/* END','/* LOST')));
});

test('Edge packages are independent and request no permissions',()=>{
  const manifest=sub=>JSON.parse(readFileSync(new URL(sub+'/manifest.json',import.meta.url),'utf8'));
  const theme=manifest('edge-theme'), tab=manifest('edge-newtab');
  assert.ok(theme.theme && !theme.chrome_url_overrides);
  assert.equal(tab.chrome_url_overrides.newtab,'index.html');
  for(const item of [theme,tab]) {
    assert.equal(item.manifest_version,3);
    assert.ok(!item.permissions && !item.host_permissions);
  }
});

test('Discord keeps links muted, channels legible, and hover differentiated',()=>{
  const css=readFileSync(new URL('vencord.css',import.meta.url),'utf8');
  const token=key=>css.match(new RegExp('--'+key+': (#[0-9A-F]{6}) !important;'))?.[1];
  assert.equal(token('text-link'),'#89AEBB');
  assert.equal(token('channels-default'),'#D7D7D7');
  assert.equal(token('interactive-text-active'),'#F076AB');
  const L=hex=>hex.slice(1).match(/../g).reduce((v,p,i)=>{
    const c=parseInt(p,16)/255;
    return v+[0.2126,0.7152,0.0722][i]*(c<=.04045?c/12.92:((c+.055)/1.055)**2.4);
  },0);
  for (const [fg,bg] of [['text-link','chat-background'],['text-link','background-base-lower'],['interactive-text-active','interactive-background-selected'],['channels-default','background-base-lowest']]) {
    assert.ok((L(token(fg))+.05)/(L(token(bg))+.05) >= 4.5,fg);
  }
  assert.ok(css.includes('text-decoration: underline !important'));
  assert.ok(!css.includes('grid-template-columns'));
});

test('apply to selected apps and remember the selection for restore',()=>{
  const fixture=fs.mkdtempSync(join(fs.realpathSync(tmpdir()),'theme-selection-'));
  try {
    const backup=join(fixture,'backup');
    const paths={code:join(fixture,'missing.json'),terminal:join(fixture,'terminal.json'),css:join(fixture,'quickCss.css')};
    fs.writeFileSync(paths.terminal,terminal);
    fs.writeFileSync(paths.css,css);
    assert.equal(manage('Backup',paths,backup,['terminal','css']).phase,'staged');
    assert.deepEqual(manage('Apply',paths,backup,['terminal']),{phase:'applied',terminal:true});
    assert.equal(readFileSync(paths.css,'utf8'),css);
    assert.throws(()=>manage('RefreshCSS',paths,backup),/Apply the theme/);
    for(const action of ['Apply','Restore'])
      assert.throws(()=>manage(action,paths,backup,['css'],true),/applied to terminal/);
    assert.deepEqual(manage('Restore',paths,backup),{phase:'restored',terminal:false});
    assert.equal(readFileSync(paths.terminal,'utf8'),terminal);
  } finally { fs.rmSync(fixture,{recursive:true,force:true}); }
});

test('extension texts exist in both languages',()=>{
  for(const folder of ['edge-theme','edge-newtab']) {
    const read=file=>readFileSync(new URL(folder+'/'+file,import.meta.url),'utf8');
    const manifest=read('manifest.json');
    assert.equal(JSON.parse(manifest).default_locale,'en');
    const used=[...manifest.matchAll(/__MSG_(\w+)__/g)].map(m=>m[1]);
    for(const language of ['en','ja']) {
      const texts=JSON.parse(read(`_locales/${language}/messages.json`));
      for(const key of used) assert.ok(texts[key].message,key);
    }
  }
});
