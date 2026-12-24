// The practice layer's look: the practice palette (`--practice-*`), a soft
// amber the shell never uses, on light cards, so the eye finds the guide at
// once without it shouting over the work. Every value comes from the tokens.

const EASE = "cubic-bezier(.2,.8,.2,1)";
const SHADOW = `0 var(--spacing-lg) var(--spacing-xxxl) color-mix(in srgb, var(--practice-scrim) 50%, transparent)`;
const ZONES = (["view", "work", "project"] as const)
  .map((zone) => `.pc-zone.${zone}{border-color:var(--practice-zone-${zone});background:color-mix(in srgb,var(--practice-zone-${zone}) 6%,transparent)}
.pc-zone.${zone} .pc-tag{background:color-mix(in srgb,var(--practice-zone-${zone}) 55%,var(--practice-keycap))}`)
  .join("\n");

export const COACH_CSS = `
.pc-layer{position:fixed;inset:0;z-index:60;pointer-events:none}
.pc-spot{position:absolute;border-radius:var(--radius-xl);box-shadow:0 0 0 var(--size-tab-indicator) var(--practice-accent),0 0 0 100vmax color-mix(in srgb,var(--practice-scrim) 20%,transparent);
  transition:left .35s ${EASE},top .35s ${EASE},width .35s ${EASE},height .35s ${EASE},box-shadow .35s}
.pc-spot.off{box-shadow:0 0 0 0 transparent,0 0 0 100vmax transparent}
.pc-zdim{position:absolute;inset:0;background:color-mix(in srgb,var(--practice-scrim) 20%,transparent);animation:pc-in .4s both}
.pc-zone{position:absolute;border-radius:var(--radius-xl);border:var(--size-tab-indicator) dashed;animation:pc-zone .5s ${EASE} both}
${ZONES}
.pc-tag{position:absolute;left:50%;top:42%;transform:translate(-50%,-50%);padding:var(--spacing-md) var(--spacing-lg);border-radius:var(--radius-xl);font-weight:700;font-size:var(--text-headline);white-space:nowrap;box-shadow:${SHADOW};text-align:center;line-height:1.35;color:var(--practice-ink)}
/* The project zone is the tool rail alone while the lane is closed, narrower than its tag, so the tag ends where the screen does. */
.pc-zone.project .pc-tag{left:auto;right:0;transform:translate(0,-50%)}
.pc-tag small{display:block;font-size:var(--text-body);font-weight:500;opacity:.8}
@keyframes pc-zone{from{opacity:0;transform:scale(.98)}to{opacity:1;transform:scale(1)}}
@keyframes pc-in{from{opacity:0}to{opacity:1}}
.pc-bubble{position:absolute;width:var(--size-practice-bubble);background:var(--practice-card);color:var(--practice-text);border-radius:var(--radius-xl);padding:var(--spacing-lg);pointer-events:auto;
  box-shadow:${SHADOW};transition:left .35s ${EASE},top .35s ${EASE};animation:pc-bubble .35s ${EASE} both}
@keyframes pc-bubble{from{opacity:0;transform:translateY(var(--spacing-sm))}to{opacity:1;transform:none}}
.pc-bubble h3{margin:0;font-size:var(--text-headline);line-height:1.35;font-weight:600}
.pc-bubble p{margin:var(--spacing-xs) 0 0;font-size:var(--text-subhead);line-height:1.5;color:var(--practice-mute)}
.pc-bubble p b{font-weight:600;color:var(--practice-text)}
.pc-via{margin-top:var(--spacing-sm);font-size:var(--text-body);color:var(--practice-mute);display:flex;gap:var(--spacing-sm);align-items:center;flex-wrap:wrap}
.pc-row{display:flex;align-items:center;justify-content:flex-end;gap:var(--spacing-md);margin-top:var(--spacing-md)}
.pc-go{font:inherit;font-size:var(--text-subhead);font-weight:600;border:0;border-radius:var(--radius-lg);padding:var(--spacing-sm) var(--spacing-md);background:var(--practice-accent);color:var(--practice-ink);cursor:pointer;display:flex;gap:var(--spacing-sm);align-items:center;white-space:nowrap;flex:none}
.pc-back{font:inherit;font-size:var(--text-body);border:0;background:none;color:var(--practice-mute);cursor:pointer;padding:var(--spacing-xs);white-space:nowrap;flex:none}
.pc-back:hover{color:var(--practice-text)}
.pc-go.pc-sub{background:color-mix(in srgb,var(--practice-ink) 8%,transparent)}
.pc-end{position:absolute;inset:0;margin:auto;height:fit-content;width:calc(var(--size-practice-bubble) * 1.2);background:var(--practice-card);color:var(--practice-text);border-radius:var(--radius-xl);padding:var(--spacing-xl);pointer-events:auto;
  box-shadow:${SHADOW};animation:pc-bubble .35s ${EASE} both}
.pc-end-dim{background:color-mix(in srgb,var(--practice-scrim) 42%,transparent)}
.pc-kick{font-size:var(--text-caption);font-weight:600;color:var(--practice-mute)}
.pc-end-head{display:flex;align-items:center;gap:var(--spacing-md)}
.pc-end h3{margin:var(--spacing-xxs) 0 0;font-size:var(--text-title);line-height:1.35;font-weight:600}
.pc-badge{flex:none;display:grid;place-items:center;width:var(--size-icon-button-standard);height:var(--size-icon-button-standard);border-radius:var(--radius-xl);background:var(--practice-accent);color:var(--practice-ink);font-weight:800;animation:pc-pop-in .45s ${EASE} both}
@keyframes pc-pop-in{0%{transform:scale(.4);opacity:0}100%{transform:scale(1);opacity:1}}
.pc-learned{list-style:none;margin:var(--spacing-md) 0 0;padding:0}
.pc-learned li{display:flex;align-items:center;gap:var(--spacing-sm);padding:var(--spacing-xs) 0;font-size:var(--text-subhead);border-top:var(--size-hairline) solid var(--practice-line)}
.pc-learned li:first-child{border-top:0}
.pc-ways{display:flex;flex-direction:column;gap:var(--spacing-xs);margin-top:var(--spacing-md)}
.pc-way{font:inherit;display:flex;align-items:center;gap:var(--spacing-sm);width:100%;text-align:left;border:var(--size-hairline) solid var(--practice-line);border-radius:var(--radius-lg);padding:var(--spacing-sm) var(--spacing-md);background:transparent;color:var(--practice-text);cursor:pointer;transition:background .2s,border-color .2s}
.pc-way:hover,.pc-way:focus-visible{background:color-mix(in srgb,var(--practice-accent) 18%,transparent);border-color:var(--practice-accent);outline:none}
.pc-way>span:first-child{flex:1;min-width:0;display:flex;flex-direction:column;gap:var(--spacing-xxs)}
.pc-way b{font-size:var(--text-subhead);font-weight:600}
.pc-way small{font-size:var(--text-body);color:var(--practice-mute)}
.pc-up{margin:var(--spacing-md) 0 0;font-size:var(--text-body);color:var(--practice-mute)}
.pc-again{margin-right:auto;margin-left:calc(var(--spacing-xs) * -1)}
.pc-keys{display:inline-flex;gap:var(--spacing-xxs);vertical-align:middle}
.pc-kc{display:inline-flex;align-items:center;justify-content:center;min-width:var(--size-control-compact);height:var(--size-control-compact);padding:0 var(--spacing-xs);border-radius:var(--radius-sm);font-size:var(--text-body);font-weight:700;background:var(--practice-keycap);color:var(--practice-keycap-ink);box-shadow:0 var(--size-hairline) 0 var(--practice-line);border:var(--size-hairline) solid var(--practice-line)}
.pc-go .pc-kc{background:color-mix(in srgb,var(--practice-keycap) 55%,transparent);border-color:transparent;box-shadow:none}
.pc-flash{position:absolute;z-index:1;left:50%;top:40%;transform:translate(-50%,-50%);display:flex;gap:var(--spacing-md);animation:pc-flash .9s ${EASE} both}
.pc-flash .pc-kc{min-width:var(--size-practice-flash-key);height:var(--size-practice-flash-key);font-size:var(--text-display);border-radius:var(--radius-xl);padding:0 var(--spacing-md);background:var(--practice-card);box-shadow:0 var(--spacing-xs) 0 var(--practice-line),${SHADOW}}
@keyframes pc-flash{0%{opacity:0;transform:translate(-50%,-50%) scale(.85)}20%{opacity:1;transform:translate(-50%,-50%) scale(1)}75%{opacity:1}100%{opacity:0}}
.pc-mode{position:absolute;left:50%;top:var(--spacing-xs);transform:translateX(-50%);display:flex;align-items:center;gap:var(--spacing-md);padding:0 var(--spacing-xs);height:var(--size-control);font-size:var(--text-body);white-space:nowrap;border-radius:var(--radius-lg);background:var(--popover);color:var(--foreground);box-shadow:var(--elevation-overlay);pointer-events:auto}
.pc-mode b{font-weight:600}
.pc-mode button{font:inherit;border:0;border-radius:var(--radius-md);padding:var(--spacing-xxs) var(--spacing-sm);background:none;color:var(--muted-foreground);cursor:pointer}
.pc-mode button:hover,.pc-mode button:focus-visible{background:var(--accent);color:var(--foreground);outline:none}
.pc-steps{display:flex;gap:var(--spacing-xxs);width:calc(var(--spacing-xxl) * 3)}
.pc-steps i{flex:1;height:var(--spacing-xs);border-radius:var(--radius-xs);background:var(--border);transition:background .35s}
.pc-steps i.on{background:var(--practice-accent)}
.pc-k{margin-left:auto}
.pc-hand{position:absolute;z-index:1;filter:drop-shadow(0 var(--spacing-xxs) var(--spacing-xs) color-mix(in srgb,var(--practice-scrim) 50%,transparent))}
.pc-hand path{fill:var(--practice-card);stroke:var(--practice-keycap-ink);stroke-width:1.2}
.pc-example{position:absolute;z-index:1;transform:translate(var(--spacing-xs),-50%);padding:0 var(--spacing-xs);border-radius:var(--radius-xl);border:var(--size-hairline) solid var(--practice-accent-strong);background:color-mix(in srgb,var(--practice-accent) 22%,var(--practice-card));color:var(--practice-ink);font-size:var(--text-caption);font-weight:600;line-height:1.5;white-space:nowrap}
`;

// The chapter list: cards on the shell's own background, chosen in the soft
// amber the guide uses, so the list and the guide read as one practice place.
export const HUB_CSS = `
.ph-page{min-height:100%;overflow:auto;background:var(--background);color:var(--foreground);display:flex;justify-content:center}
.ph-col{width:min(var(--size-practice-hub),100% - var(--spacing-xxl));padding:calc(var(--spacing-xxxl) * 2) 0 var(--spacing-xxxl)}
.ph-head{display:flex;align-items:center;justify-content:space-between;gap:var(--spacing-md)}
.ph-col h1{margin:0;font-size:var(--text-display);font-weight:600;letter-spacing:-.01em}
.ph-lead{margin:var(--spacing-sm) 0 0;font-size:var(--text-title);line-height:1.55;color:var(--muted-foreground)}
.ph-again{margin:var(--spacing-xxs) 0 var(--spacing-xl);font-size:var(--text-subhead);color:var(--muted-foreground)}
.ph-grid{list-style:none;margin:0;padding:0;display:grid;grid-template-columns:repeat(auto-fill,minmax(calc(var(--size-practice-hub) / 3 - var(--spacing-md)),1fr));gap:var(--spacing-md)}
.ph-cell{opacity:0;transform:translateY(var(--spacing-md));animation:ph-deal .45s cubic-bezier(.2,.8,.2,1) forwards}
@keyframes ph-deal{to{opacity:1;transform:none}}
@media (prefers-reduced-motion:reduce){.ph-cell{animation:none;opacity:1;transform:none}}
.ph-card.ph-card{height:100%;flex-direction:column;align-items:stretch;gap:0;padding:0;overflow:hidden;border-radius:var(--radius-xl);box-shadow:inset 0 0 0 var(--size-hairline) var(--border);transition:box-shadow .2s,transform .2s}
.ph-card.ph-card:hover{background:transparent}
.ph-card.on{box-shadow:inset 0 0 0 var(--size-hairline) var(--practice-accent),0 0 0 var(--spacing-xxs) color-mix(in srgb,var(--practice-accent) 22%,transparent);transform:translateY(calc(var(--spacing-xxs) * -1))}
.ph-card .pv{border-bottom:var(--size-hairline) solid var(--border)}
.ph-meta{display:flex;flex-direction:column;gap:var(--spacing-xxs);padding:var(--spacing-sm) var(--spacing-md) var(--spacing-md);min-width:0}
.ph-top{display:flex;align-items:center;justify-content:space-between;gap:var(--spacing-xs)}
.ph-top small{font-size:var(--text-caption);color:var(--muted-foreground)}
.ph-meta b{font-size:var(--text-title);font-weight:600}
.ph-sum{font-size:var(--text-body);line-height:1.45;color:var(--muted-foreground);display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical;overflow:hidden;white-space:normal}
.ph-chip{flex:none;font-size:var(--text-micro);font-weight:600;padding:0 var(--spacing-xs);border-radius:var(--radius-xl);color:var(--muted-foreground);box-shadow:inset 0 0 0 var(--size-hairline) color-mix(in srgb,var(--foreground) 14%,transparent)}
.ph-chip.paused,.ph-chip.changed{color:var(--practice-accent-strong);box-shadow:inset 0 0 0 var(--size-hairline) color-mix(in srgb,var(--practice-accent-strong) 50%,transparent)}
.ph-chip.done{color:var(--practice-accent);box-shadow:none}
.ph-section{margin-top:var(--spacing-xxxl)}
.ph-section h2{margin:0;font-size:var(--text-headline);font-weight:600}
.ph-section-lead{margin:var(--spacing-xxs) 0 var(--spacing-lg);font-size:var(--text-subhead);color:var(--muted-foreground)}
.ph-keys{margin:var(--spacing-lg) 0 0;font-size:var(--text-body);color:var(--muted-foreground)}
.ph-note{margin:var(--spacing-xs) 0 0;font-size:var(--text-body);color:var(--practice-accent-strong)}
.ph-detail.ph-detail{width:min(var(--size-practice-hub) * .75,100% - var(--spacing-xxl))}
.ph-detail .pv{flex:none}
.ph-body{display:flex;flex-direction:column;gap:var(--spacing-xxs);padding:var(--spacing-lg) var(--spacing-lg) 0;overflow:auto}
.ph-body small{font-size:var(--text-caption);color:var(--muted-foreground)}
.ph-title{margin:0;font-size:var(--text-headline);font-weight:600}
.ph-desc{margin:0;font-size:var(--text-subhead);line-height:1.5;color:var(--muted-foreground)}
.ph-learn-head{margin:var(--spacing-md) 0 var(--spacing-xxs);font-size:var(--text-caption);font-weight:600;color:var(--muted-foreground)}
.ph-learn{list-style:none;margin:0;padding:0;display:flex;flex-direction:column;gap:var(--spacing-xxs)}
.ph-learn li{display:flex;align-items:center;justify-content:space-between;gap:var(--spacing-sm);padding:var(--spacing-xs) var(--spacing-sm);border-radius:var(--radius-md);background:var(--secondary);font-size:var(--text-body)}
.ph-foot.ph-foot{padding:var(--spacing-lg)}
`;
