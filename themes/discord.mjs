export function discordRules(p, vars) {
  const link='#89AEBB';
  const sidebar='#151818', raised='#1B2020', muted='#98A7A7', white='#F3F6F7';
  const dark=':root:is(.theme-dark,.theme-midnight,.theme-darker,.theme-onyx)';
  const app=dark+' #app-mount';
  const channel=app+' :is([class^="sidebar_"],[class^="privateChannels_"],[data-list-id="channels"])';
  const assign=(names,color)=>{for(const n of names.split(' '))vars[n]=color;};
  assign('app-frame-background background-base-lowest background-tertiary','#0D0F10');
  assign('__header-bar-background background-secondary-alt background-base-lower custom-channel-members-bg background-code modal-footer-background scrollbar-thin-track',sidebar);
  assign('background-base-low background-gradient-highest chat-background chat-background-default home-background modal-background',p.background);
  assign('bg-surface-raised custom-status-bubble-background custom-status-bubble-background-color card-background-default',raised);
  assign('background-surface-high input-background-default channeltextarea-background control-secondary-background-default',p.panel);
  assign('channels-default interactive-normal interactive-text-default text-default input-text-default control-secondary-text-default icon-default',p.text);
  assign('text-subtle chat-text-muted text-muted channel-icon icon-muted icon-subtle interactive-icon-default input-placeholder-text-default channel-text-area-placeholder',muted);
  assign('text-strong interactive-icon-hover interactive-text-hover icon-strong',white);
  assign('text-feedback-info icon-feedback-info control-brand-foreground-new',p.pinned);
  assign('interactive-icon-active interactive-text-active focus-primary __adaptive-focus-ring-color text-brand control-brand-foreground brand-500 brand-experiment',p.active);
  assign('chat-border border-muted input-border-default','#2D3838');
  assign('background-mod-muted message-background-hover','#FFFFFF08');
  assign('interactive-background-hover background-mod-normal',p.inactive+'55');
  assign('interactive-background-selected interactive-background-active background-mod-strong background-mod-selected','#103336');
  assign('message-mentioned-background-default message-reacted-background-default',p.active+'18');
  assign('message-mentioned-background-hover',p.active+'28');
  assign('control-primary-background-default',p.active);
  assign('control-primary-background-hover','#F795BD');
  assign('control-primary-background-active','#DD689A');
  assign('control-primary-text-default control-primary-text-hover control-primary-text-active',p.background);
  assign('text-link text-link-low-saturation',link);
  assign('text-feedback-positive icon-feedback-positive',p.ok);
  assign('text-feedback-critical icon-feedback-critical',p.warning);
  const rule=(selector,props)=>selector+' {\n'+Object.entries(props).map(([k,v])=>'  '+k+': '+v+' !important;').join('\n')+'\n}';
  return [
    '/* Quixotic Night • colors only. Keep Vencord layout and individual role colors. */',
    rule([dark+'.visual-refresh', dark, app, '#app-mount :is(.theme-dark,.theme-midnight,.theme-darker,.theme-onyx)'].join(',\n'),
      Object.fromEntries(Object.entries(vars).map(([k,v])=>['--'+k,v]))),
    rule(app+' :is([class*="markup_"],[class*="messageContent_"],[class*="embedDescription_"]) a:is([href^="https://"],[href^="http://"]):not([class*="mention"])',{color:link}),
    rule(app+' :is([class*="markup_"],[class*="messageContent_"]) a[href^="http"]:hover',{'text-decoration':'underline','text-decoration-color':link}),
    rule(channel,{'--channels-default':p.text,'--interactive-text-default':p.text,'--channel-icon':muted,'--interactive-icon-default':muted,'--interactive-text-active':p.active,'--interactive-icon-active':p.active,'--text-muted':muted}),
    rule(channel+' :is([class*="modeSelected_"],[aria-selected="true"],[aria-current="page"]) :is([class^="name_"],[class^="channelName_"],[class^="icon_"])',{color:p.active}),
    rule(app+' :is(button.vc-btn-primary,button[class^="button_"][class*=" primary_"])',{color:p.background,'background-color':p.active}),
    rule(app+' :is(button.vc-btn-primary,button[class^="button_"][class*=" primary_"]):hover',{'background-color':'#F795BD'}),
    rule(app+' ::selection',{background:p.selected,color:white})
  ].join('\n');
}
