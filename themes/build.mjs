// Writes every theme file from palette.json. Manage.ps1 only applies the result.
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';

const root = import.meta.dirname;
const p = JSON.parse(readFileSync(resolve(root, 'palette.json'), 'utf8'));
const name = 'Quixotic Night';
const save = (relative, object) => {
  const path = resolve(root, relative);
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, (typeof object === 'string' ? object : JSON.stringify(object, null, 2)) + '\n');
};
const rgb = hex => hex.slice(1).match(/../g).map(chunk => parseInt(chunk, 16));
const ansi = {
  black: p.panel, red: p.warning, green: p.ok, yellow: '#EDBD76',
  blue: '#69A6DA', purple: p.paused, cyan: '#4BC1C5', white: p.text,
  brightBlack: '#858F95', brightRed: '#FF8585', brightGreen: '#7AE8B2', brightYellow: '#FFDD9B',
  brightBlue: '#8FCAFA', brightPurple: p.active, brightCyan: p.pinned, brightWhite: '#F7FAFA',
};
save('terminal/Quixotic-Night.json', {
  name, background: p.background, foreground: p.text, selectionBackground: p.selected,
  cursorColor: p.active, ...ansi,
});

const token = (scope, foreground, fontStyle='') => ({scope, settings:{foreground,fontStyle}});
save('vscode/package.json', {
  name: 'quixotic-night', publisher: '4equest', license: 'MIT', displayName: name, version: '1.0.0',
  description: 'A charcoal and rose color theme.',
  engines: { vscode: '^1.85.0' }, categories: ['Themes'],
  contributes: { themes: [{label: name, uiTheme: 'vs-dark', path: './themes/night.json'}] }
});
save('vscode/themes/night.json', {
  name, type: 'dark', semanticHighlighting: true,
  colors: {
    'foreground': p.text, 'descriptionForeground': '#A4B0B3', 'focusBorder': p.active,
    'selection.background': p.selected, 'errorForeground': p.warning, 'icon.foreground': p.text,
    'editor.background': p.background, 'editor.foreground': p.text, 'editorCursor.foreground': p.active,
    'editor.selectionBackground': p.selected, 'editor.inactiveSelectionBackground': p.inactive+'A0',
    'editor.selectionHighlightBackground': p.pinned+'30', 'editor.lineHighlightBackground': '#192021',
    'editor.findMatchBackground': p.active+'65', 'editor.findMatchHighlightBackground': p.active+'40',
    'editor.wordHighlightBackground': p.selected+'88', 'editor.linkedEditingBackground': p.paused+'40',
    'editorLineNumber.foreground': '#758489', 'editorLineNumber.activeForeground': p.active,
    'editorIndentGuide.background1': '#293738', 'editorIndentGuide.activeBackground1': p.selected,
    'editorWhitespace.foreground': '#354344', 'editorBracketMatch.border': p.pinned,
    'editorGutter.addedBackground': p.ok, 'editorGutter.deletedBackground': p.warning,
    'editorGutter.modifiedBackground': ansi.blue, 'editorError.foreground': p.warning,
    'editorWarning.foreground': ansi.yellow, 'editorInfo.foreground': p.pinned,
    'editorWidget.background': '#181E1F', 'editorWidget.border': p.inactive,
    'editorGroupHeader.tabsBackground': '#0D0F10', 'editorGroup.border': p.inactive,
    'tab.activeBackground': p.background, 'tab.activeForeground': p.text,
    'tab.activeBorderTop': p.active, 'tab.inactiveBackground': '#151919',
    'tab.inactiveForeground': '#9BA8A9', 'tab.border': '#0D0F10',
    'activityBar.background': '#0D0F10', 'activityBar.foreground': p.active,
    'activityBar.activeBorder': p.active,'activityBar.inactiveForeground': '#899698',
    'activityBarBadge.background': p.active, 'activityBarBadge.foreground': p.background,
    'sideBar.background': '#141818', 'sideBar.foreground': p.text,
    'sideBarSectionHeader.background': p.panel, 'sideBarTitle.foreground': p.text,
    'list.activeSelectionBackground': p.selected, 'list.activeSelectionForeground': '#FFFFFF',
    'list.inactiveSelectionBackground': '#1F343B', 'list.hoverBackground': p.panel,
    'list.highlightForeground': p.pinned, 'list.focusOutline': p.inactive,
    'titleBar.activeBackground': '#101313', 'titleBar.activeForeground': p.text,
    'titleBar.inactiveBackground': '#0D0F10', 'statusBar.background': '#151919',
    'statusBar.foreground': p.text, 'statusBar.border': p.inactive, 'statusBar.noFolderBackground': p.background,
    'statusBar.debuggingBackground': p.active, 'statusBar.debuggingForeground': p.background,
    'statusBarItem.remoteBackground': p.selected, 'statusBarItem.remoteForeground': '#FFFFFF',
    'panel.background': p.background, 'panel.border': p.inactive, 'panelTitle.activeBorder': p.active,
    'button.background': p.active, 'button.foreground': p.background, 'button.hoverBackground': '#FF9CC4',
    'button.secondaryBackground': p.selected, 'button.secondaryForeground': '#FFFFFF',
    'dropdown.background': p.panel, 'dropdown.border': p.inactive, 'input.background': p.panel,
    'input.foreground': p.text, 'input.border': p.inactive, 'inputOption.activeBorder': p.pinned,
    'progressBar.background': p.active, 'textLink.foreground': p.pinned,
    'gitDecoration.addedResourceForeground': p.ok, 'gitDecoration.modifiedResourceForeground': ansi.blue,
    'gitDecoration.deletedResourceForeground': p.warning,'notificationCenterHeader.background': p.panel,
    'notifications.background': '#181E1F','notifications.border': p.inactive,
    'terminal.foreground': p.text, 'terminalCursor.foreground': p.active, 'terminal.selectionBackground': p.selected,
    ...Object.fromEntries(Object.entries(ansi).map(([key,value]) => ['terminal.ansi'+key[0].toUpperCase()+key.slice(1),value])),
  },
  tokenColors:[
    token(['comment','punctuation.definition.comment'],'#859696','italic'),
    token(['keyword','storage.type','storage.modifier','entity.name.tag'],p.active),
    token(['entity.name.function','support.function','meta.function-call.generic'],p.pinned),
    token(['string','markup.inline.raw'],ansi.brightGreen),
    token(['constant.numeric','constant.language','constant.character','constant.other'],ansi.yellow),
    token(['entity.name.type','entity.name.class','support.type','support.class'],ansi.brightBlue),
    token(['variable.parameter','entity.other.attribute-name'],ansi.brightYellow),
    token(['keyword.operator','punctuation.accessor'],'#BCCDD0'),
    token(['constant.character.escape','variable.language'],p.paused),
    token(['invalid.illegal','markup.deleted'],p.warning),
    token(['markup.inserted'],p.ok), token(['markup.heading'],p.active,'bold'),
    token(['markup.underline.link'],p.pinned,'underline'),
  ],
  semanticTokenColors: {
    function:p.pinned, method:p.pinned, class:ansi.brightBlue, interface:ansi.brightBlue,
    enumMember:ansi.yellow, parameter:ansi.brightYellow, keyword:p.active,
    'variable.readonly':ansi.yellow, 'variable.defaultLibrary':p.paused,
  }
});

save('edge-theme/manifest.json', {
  manifest_version:3, version:'1.0.0', name, description:'__MSG_description__', default_locale:'en',
  theme:{colors:Object.fromEntries(Object.entries({
    frame:'#0D0F10', frame_inactive:'#141818', toolbar:p.panel, tab_text:p.active,
    tab_background_text:p.text, bookmark_text:p.text, toolbar_button_icon:p.text,
    omnibox_background:p.background, omnibox_text:p.text, ntp_background:p.background,
    ntp_text:p.text, ntp_link:p.pinned, button_background:p.selected,
  }).map(([key,value])=>[key,rgb(value)]))}
});
save('edge-newtab/manifest.json', {
  manifest_version:3, version:'1.0.0', name:'__MSG_name__',
  description:'__MSG_description__', default_locale:'en',
  chrome_url_overrides:{newtab:'index.html'}
});
const messages = {
  'edge-theme': {
    en: {description:'A charcoal and rose color theme.'},
    ja: {description:'チャコールとローズの配色テーマです。'},
  },
  'edge-newtab': {
    en: {name:'Quixotic Night New Tab', title:'New tab', description:'Shows the time and date on a new tab. Nothing is sent over the network.'},
    ja: {name:'Quixotic Night 新しいタブ', title:'新しいタブ', description:'新しいタブに日付と時刻を表示します。外部との通信はありません。'},
  },
};
for (const [folder, languages] of Object.entries(messages)) {
  for (const [language, texts] of Object.entries(languages)) {
    save(`${folder}/_locales/${language}/messages.json`,
      Object.fromEntries(Object.entries(texts).map(([key, message]) => [key, {message}])));
  }
}
save('edge-newtab/palette.css', ':root {\n'+Object.entries(p).map(([k,v])=>'  --'+k+': '+v+';').join('\n')+'\n}');

const variables = {
  'background-primary':p.background, 'background-secondary':'#171B1B',
  'background-secondary-alt':'#151818','background-tertiary':'#0D0F10',
  'background-base-lowest':'#0D0F10','background-base-lower':'#151818',
  'background-base-low':p.background,'background-surface-high':p.panel,
  'background-surface-higher':'#272D2D','background-surface-highest':'#2D3637',
  'background-floating':'#1C2020','background-modifier-selected':p.selected+'AB',
  'background-modifier-hover':p.inactive+'47','background-mod-selected':p.selected+'AB',
  'background-mod-normal':p.inactive+'47','background-mod-subtle':p.inactive+'30',
  'background-mentioned':p.active+'18','background-mentioned-hover':p.active+'28',
  'background-mention-highlight':p.active+'18','background-mention-hover':p.active+'28',
  'channeltextarea-background':p.panel,'chat-background-default':p.background,
  'chat-background':p.background,'input-background':p.panel,'input-background-default':p.panel,
  'header-primary':'#F3F6F7', 'header-secondary':'#B0BFC4','text-normal':p.text,
  'text-default':p.text,'text-link':p.pinned,'text-muted':'#96A6A8','channels-default':'#B0BEC0',
  'interactive-active':p.active,'interactive-hover':'#F7B7D1','interactive-normal':p.text,
  'brand-500':p.selected,'brand-experiment':p.selected,'brand-360':p.pinned,
  'text-brand':p.active,'text-positive':p.ok,'text-warning':'#EDBD76',
  'text-danger':p.warning,'status-danger':p.warning,'status-positive':p.ok,
  'border-subtle':p.inactive+'77','border-normal':p.inactive,
  'scrollbar-thin-thumb':p.selected,'scrollbar-auto-thumb':p.selected,
  'scrollbar-auto-track':p.background, 'focus-primary':p.active,
  'mention-foreground':p.active,'mention-background':p.active+'26',
};
import {discordRules} from './discord.mjs';
save('vencord.css', discordRules(p, variables));
