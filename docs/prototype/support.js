window.DCLogic = class { constructor(){this.props={};this.state={}} setState(u){const p=typeof u==='function'?u(this.state):u; this.state={...this.state,...p}; this.__r&&this.__r()} };
addEventListener('DOMContentLoaded', () => {
  const src = document.querySelector('script[data-dc-script]').textContent;
  const C = new Function(src + ';return Component')(); const c = new C();
  const root = document.querySelector('x-dc'); root.querySelector('helmet').childNodes.forEach(n=>document.head.appendChild(n.cloneNode(true))); root.querySelector('helmet').remove();
  const tpl = [...root.childNodes].map(n=>n.cloneNode(true));
  const get=(s,p)=>p.split('.').reduce((o,k)=>o?.[k],s);
  const fill=(t,s)=>t.replace(/\{\{\s*([\w.$]+)\s*\}\}/g,(_,p)=>get(s,p)??'');
  function build(n,s,parent){
    if(n.nodeType===3){parent.appendChild(document.createTextNode(fill(n.textContent,s)));return}
    if(n.nodeType!==1)return;
    const t=n.localName;
    if(t==='sc-for'){const l=get(s,n.getAttribute('list').slice(2,-2).trim())||[];l.forEach(it=>n.childNodes.forEach(k=>build(k,{...s,[n.getAttribute('as')]:it},parent)));return}
    if(t==='sc-if'){if(get(s,n.getAttribute('value').slice(2,-2).trim()))n.childNodes.forEach(k=>build(k,s,parent));return}
    const el=document.createElementNS(n.namespaceURI,t); const refs=[];
    for(const a of n.attributes){const m=a.value.match(/^\{\{\s*([\w.$]+)\s*\}\}$/);
      if(m&&a.name.startsWith('on')){const ev=a.name.slice(2).replace('doubleclick','dblclick');const f=get(s,m[1]);el['on'+ev]=f}
      else if(a.name==='ref')refs.push(get(s,m[1]));
      else el.setAttribute(a.name,fill(a.value,s))}
    n.childNodes.forEach(k=>build(k,s,el)); parent.appendChild(el); refs.forEach(f=>requestAnimationFrame(()=>{}) && 0); refs.forEach(f=>window.__refs.push([f,el]));
  }
  let keep=null;
  c.__r=()=>{window.__refs=[];const v=c.renderVals();const f=document.createDocumentFragment();tpl.forEach(n=>build(n,v,f));
    if(!keep){root.replaceChildren(f);keep=root.querySelector('main');window.__refs.forEach(([fn,el])=>fn(el));return}
    root.replaceChildren(f); const m=root.querySelector('main'); keep.replaceChildren(...m.childNodes); m.replaceWith(keep);};
  c.__r(); window.__c=c;
});
