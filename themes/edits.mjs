import {readFileSync} from 'node:fs';
import {isDeepStrictEqual as equal} from 'node:util';
import jsonc from 'jsonc-parser';

const resource = file => readFileSync(new URL(file,import.meta.url), 'utf8').replaceAll('\r\n','\n');
export const scheme = JSON.parse(resource('terminal/Quixotic-Night.json'));
export const name = scheme.name;
const start = '/* BEGIN 4equest.quixotic-night */';
const end = '/* END 4equest.quixotic-night */';
const block = [start,resource('vencord.css').trimEnd(),end].join('\n');
const setting = 'workbench.colorTheme';
const options = { allowTrailingComma:true };

export function parse(text) {
  const errors = [];
  const value = jsonc.parse(text.replace(/^\ufeff/,''),errors,options);
  if (errors.length || !value || typeof value !== 'object') {
    throw Error('JSONC syntax error at ' + (errors[0]?.offset ?? 0));
  }
  return value;
}
function set(source,path,value) {
  const bom = source.startsWith('\ufeff') ? '\ufeff' : '';
  const text = source.slice(bom.length);
  // jsonc-parser 3.3.1 can lose an array bracket or leave a trailing comma
  // in an empty object. Remove only the requested node and its own comma.
  if(value===undefined) {
    const parent=jsonc.findNodeAtLocation(jsonc.parseTree(text,[],options),path.slice(0,-1));
    const key=path.at(-1);
    const index=typeof key==='number' ? key : parent?.children?.findIndex(p=>p.children?.[0].value===key);
    const child=parent?.children?.[index];
    if(!child) return source;
    const edits=[{offset:child.offset, length:child.length, content:''}];
    const scanner=jsonc.createScanner(text,true);
    scanner.setPosition(child.offset+child.length);
    if(scanner.scan()===jsonc.SyntaxKind.CommaToken) {
      edits.push({offset:scanner.getTokenOffset(),length:1,content:''});
    } else if(index>0) {
      const prev=parent.children[index-1];
      scanner.setPosition(prev.offset+prev.length);
      if(scanner.scan()!==jsonc.SyntaxKind.CommaToken) throw Error('Missing scheme separator');
      edits.push({offset:scanner.getTokenOffset(),length:1,content:''});
    }
    const out=bom+jsonc.applyEdits(text,edits);
    parse(out);
    return out;
  }
  const changes=jsonc.modify(text,path,value,{
    formattingOptions:{ insertSpaces:true,tabSize:4,eol:text.includes('\r\n')?'\r\n':'\n' }
  });
  const out=bom + jsonc.applyEdits(text,changes);
  parse(out);
  return out;
}
function inspectCSS(text) {
  const count = text.split(start).length-1;
  const closes = text.split(end).length-1;
  if (count !== closes || count > 1 || text.indexOf(end)<text.indexOf(start)) {
    throw Error('Vencord QuickCSS has incomplete or duplicate Quixotic markers');
  }
  return count ? text.slice(text.indexOf(start),text.indexOf(end)+end.length) : null;
}

// Terminal omits sections that still use built-in defaults. The fallback
// objects are for reading only. Restore must not re-create reset sections.
function terminalParts(cfg) {
  return {
    defaults:cfg.profiles?.defaults ?? {},
    list:cfg.profiles?.list ?? [],
    schemes:cfg.schemes ?? [],
  };
}

// Terminal may change the casing of a GUID when saving. Keep the spelling
// in the user's JSONC and normalize only the identity used for comparisons.
const guidKey = guid => typeof guid==='string' ? guid.toLowerCase() : guid;

function duplicatedThemeSetting(kind,text) {
  // JSONC reads the last duplicate while modify() edits the first. Check
  // decoded keys only along the paths we use to find and restore settings.
  const root=jsonc.parseTree(text.replace(/^\ufeff/,''),[],options);
  const repeated=(node,...keys)=>keys.some(key=>
    node?.children?.filter(p=>p.type==='property' && p.children[0].value===key).length>1);
  if(kind==='code') return repeated(root,setting);
  const at=(...path)=>jsonc.findNodeAtLocation(root,path);
  if(repeated(root,'profiles','schemes') || repeated(at('profiles'),'defaults','list')) return true;
  const defaults=at('profiles','defaults');
  const profiles=at('profiles','list')?.children ?? [];
  const guids=new Set();
  for(const profile of [defaults,...profiles]) {
    if(!profile) continue;
    if(repeated(profile,'colorScheme') ||
       repeated(jsonc.findNodeAtLocation(profile,['colorScheme']),'light','dark')) return true;
    if(profile===defaults) continue;
    // Restore locates each profile by GUID, even if the user reorders it.
    const guid=guidKey(jsonc.findNodeAtLocation(profile,['guid'])?.value);
    if(repeated(profile,'guid') || (guid && guids.has(guid))) return true;
    if(guid) guids.add(guid);
  }
  const schemes=at('schemes')?.children ?? [];
  return schemes.some(s=>repeated(s,'name')) ||
    schemes.filter(s=>jsonc.findNodeAtLocation(s,['name'])?.value===name).length>1;
}

function removeEmptySection(text,path) {
  const tree=jsonc.parseTree(text.replace(/^\ufeff/,''),[],options);
  const node=jsonc.findNodeAtLocation(tree,path);
  if(!node || node.children?.length) return text;
  // Retain a comment the user added inside an otherwise empty section.
  const raw=text.replace(/^\ufeff/,'').slice(node.offset,node.offset+node.length);
  return raw.includes('/') ? text : set(text,path,undefined);
}

export function status(kind,text) {
  if(kind==='css') return !!inspectCSS(text);
  const cfg=parse(text);
  if(duplicatedThemeSetting(kind,text)) return false;
  if(kind==='code') return cfg[setting]===name;
  const {defaults,schemes}=terminalParts(cfg);
  return defaults.colorScheme===name && schemes.some(x=>x.name===name);
}

export function apply(kind,text) {
  if(kind==='css') {
    const existing=inspectCSS(text);
    if(existing && existing.replaceAll('\r\n','\n')!==block) throw Error('Existing Quixotic CSS was edited');
    if(existing) return text;
    const nl = text.includes('\r\n')?'\r\n':'\n';
    return text+nl+block.replaceAll('\n',nl)+nl;
  }
  const cfg=parse(text);
  if(duplicatedThemeSetting(kind,text)) {
    throw Error(kind==='code' ? 'Duplicate workbench.colorTheme in VS Code settings' :
      'Duplicate Windows Terminal profile or color scheme setting');
  }
  if(kind==='code') return cfg[setting]===name ? text : set(text,[setting],name);
  const {defaults,list,schemes}=terminalParts(cfg);
  const old=defaults.colorScheme;
  const found=schemes.find(s=>s.name===name);
  if(found && !equal(found,scheme)) throw Error('Windows Terminal has a different same-named scheme');
  if(!found) text=set(text,['schemes',-1],scheme);
  if(old!==name) {
    text=set(text,['profiles','defaults','colorScheme'],name);
    list.forEach((p,i)=>{
      if(p.guid && typeof old==='string' && p.colorScheme===old) {
        text=set(text,['profiles','list',i,'colorScheme'],name);
      }
    });
  }
  return text;
}

// A clean restore is byte-for-byte. When another editor has saved the file,
// only revert values we still own. Match Terminal profiles by GUID, never index.
export function restore(kind,before,after,now) {
  if(now===after) return before;
  if(before===after || now===before) return now;
  if(kind==='css') {
    const expected=inspectCSS(after);
    const current=inspectCSS(now);
    if(!current) return now;
    if(current.replaceAll('\r\n','\n')!==expected.replaceAll('\r\n','\n')) {
      console.warn('Keeping a user-edited Quixotic CSS block');
      return now;
    }
    return now.replace(current,'');
  }
  const original=parse(before), live=parse(now);
  if(duplicatedThemeSetting(kind,now) || duplicatedThemeSetting(kind,before)) {
    console.warn(kind==='code' ? 'Keeping duplicate VS Code theme settings' :
      'Keeping duplicate Windows Terminal settings');
    return now;
  }
  if(kind==='code') return live[setting]===name ? set(now,[setting],original[setting]) : now;
  const orig=terminalParts(original), changed=terminalParts(parse(after)), current=terminalParts(live);
  if(current.defaults.colorScheme===name && orig.defaults.colorScheme!==name) {
    now=set(now,['profiles','defaults','colorScheme'],orig.defaults.colorScheme);
    if(!original.profiles?.defaults) now=removeEmptySection(now,['profiles','defaults']);
    if(!original.profiles) now=removeEmptySection(now,['profiles']);
  }
  current.list.forEach((profile,i)=>{
    if(!profile.guid || profile.colorScheme!==name) return;
    const key=guidKey(profile.guid);
    const source=orig.list.find(p=>guidKey(p.guid)===key);
    const target=changed.list.find(p=>guidKey(p.guid)===key);
    if(source && source.colorScheme!==name && target?.colorScheme===name) {
      now=set(now,['profiles','list',i,'colorScheme'],source.colorScheme);
    }
  });
  const idx=current.schemes.findIndex(s=>s.name===name);
  if(idx>=0 && !orig.schemes.some(s=>s.name===name)) {
    const result=terminalParts(parse(now));
    const used=[result.defaults,...result.list].some(p=>
      p.colorScheme===name || Object.values(p.colorScheme??{}).includes(name));
    if(!used && equal(current.schemes[idx],changed.schemes.find(s=>s.name===name))) {
      now=set(now,['schemes',idx],undefined);
      if(!original.schemes) now=removeEmptySection(now,['schemes']);
    } else console.warn('Keeping a referenced or edited Terminal scheme');
  }
  return now;
}

