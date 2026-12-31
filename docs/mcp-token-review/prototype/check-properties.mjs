// parity: every property and every operation, once natively and once through the scripts, on the real server
import fs from 'node:fs';import {connect,Gateway,PROPS,HELP} from './gateway.mjs';import {tools,instructions} from './catalog.mjs'
import{createRequire}from'node:module';import path from'node:path'
const bench=path.resolve(import.meta.dirname,'../../../examples/mcp-benchmark');const{get_encoding}=createRequire(bench+'/package.json')('tiktoken')

const e=get_encoding('o200k_base'),n=t=>e.encode_ordinary(typeof t==='string'?t:JSON.stringify(t)).length
const strip=ts=>ts.map(({annotations,...t})=>t);console.log('catalog',n({tools:strip(tools)}),'with annotations',n({tools}),'instructions',n(instructions),'edit chars',tools[1].inputSchema.properties.script.description.length,'help',Object.entries(HELP).map(([k,v])=>k+' '+n(v)).join(', '))
const s=connect({url:process.env.DRAFTNOOK_URL,token:process.env.DRAFTNOOK_TOKEN});const g=new Gateway(s);let bad=0,ok=0
const norm=x=>{const y=structuredClone(x);(function w(z){delete z.id;delete z.next;if(z.props){delete z.props.name}(z.children||[]).forEach(w)})(y);return JSON.stringify(y)}
const edit=async t=>{const r=await g.edit({script:t,dir:(bench+'/assets')});if(r.error){bad++;console.log('FAIL edit\n'+t+'\n  '+r.text.slice(0,400))}return r}
const same=(name,a,b)=>{if(a===b)ok++;else{bad++;console.log('DIFF',name,'\n  native  ',a.slice(0,600),'\n  scripts ',b.slice(0,600))}}
const get=id=>{if(id===undefined)throw Error('test without an ID');return s.raw('get_layers',{id,depth:9,compact:false})}
await s.raw('set_variables',{collection:'T',modes:['Light','Dark'],variables:[{name:'ink',kind:'color',values:{Light:'#132E45',Dark:'#FFFFFF'}},{name:'n8',kind:'number',values:{Light:8,Dark:8}},{name:'say',kind:'text',values:{Light:'Hi',Dark:'Ho'}},{name:'on',kind:'boolean',values:{Light:true,Dark:true}}]})
const V=Object.fromEntries((await s.raw('list_variables',{})).items.map(v=>[v.name,v.id]))
// properties: [native props, script words], tested on create and on change
const F='frame',T='text',R='rectangle';const cases=[
[F,{x:5,y:6,width:200,height:90,fill:'#FFFFFF'},'5,6,200,90 #FFF'],[F,{width:200,height:90,rotation:12},'200x90 rotation=12'],
[F,{layout:'row',gap:4,padding:[1,2,3,4],align_x:'center',align_y:'baseline'},'layout=row gap=4 padding=1,2,3,4 align_x=center align_y=baseline'],
[F,{layout:'row',width:300,wrap:true,row_gap:9,gap:3},'layout=row w=300 wrap row_gap=9 gap=3'],[F,{layout:'column',spread:true,padding:[8,8,8,8],align_x:'end',height:200},'layout=column spread padding=8 align_x=end h=200'],
[F,{layout:'grid',columns:['1fr',200,'hug'],rows:[40,'1fr'],gap:5,row_gap:6,width:500,height:300},'layout=grid columns=1fr,200,hug rows=40,1fr gap=5 row_gap=6 500x300'],[F,{layout:'grid',columns:3,width:500},'layout=grid columns=3 w=500'],
[F,{clip:false,scroll:'vertical'},'clip=false scroll=vertical'],[F,{layout:'row',width_mode:'fixed',width:120,height_mode:'hug'},'layout=row w=fixed w=120 h=hug'],
[F,{fill:{gradient:'linear',angle:90,stops:[{at:0,color:'#FF0000'},{at:1,color:'#0000FF80'}]}},'linear(90,#F00@0,#0000FF80@1)'],[F,{fill:{gradient:'radial',stops:[{at:0,color:'#FF0000'},{at:.5,color:V.ink}]}},'radial(#F00@0,$ink@0.5)'],
[F,{fill:{gradient:'angular',stops:[{at:0,color:'#FF0000'},{at:1,color:'#00FF00'}]}},'angular(#F00@0,#0F0@1)'],[F,{fill:{gradient:'diamond',stops:[{at:0,color:'#FF0000'},{at:1,color:'#00FF00'}]}},'diamond(#F00,#0F0)'],
[R,{fill:'none',stroke:'#112233',stroke_width:3,stroke_position:'outside'},'none stroke=#123,3,outside'],[R,{stroke:'#112233',stroke_width:[0,0,1,0]},'stroke=#123,0,0,1,0'],[R,{stroke:'#112233',stroke_width:2,stroke_dashes:[4,2]},'stroke=#123,2 stroke_dashes=4,2'],
[R,{radius:9},'radius=9'],[R,{radius:[1,2,3,4]},'radius=1,2,3,4'],[R,{opacity:.4,blend:'multiply',visible:false},'opacity=0.4 blend=multiply visible=false'],[R,{locked:true},'locked','create'],
[R,{effects:[{kind:'drop_shadow',x:0,y:8,blur:24,spread:-2,color:'#00000022'},{kind:'drop_shadow',x:1,y:2,blur:3,spread:0,color:V.ink}]},'shadow=0,8,24,-2,#00000022;1,2,3,0,$ink'],[R,{effects:[{kind:'inner_shadow',x:0,y:1,blur:2,spread:0,color:'#000000'}]},'inner_shadow=0,1,2,0,#000'],
[R,{effects:[{kind:'layer_blur',blur:5}]},'blur=5'],[R,{effects:[{kind:'background_blur',blur:5}]},'backdrop_blur=5'],[R,{mask:'alpha'},'mask=alpha'],[R,{mask:'outline'},'mask=outline'],[R,{mask:'brightness'},'mask=brightness'],
[R,{pin_x:'both',pin_y:'scale'},'pin_x=both pin_y=scale'],[R,{pin_x:'end',pin_y:'center',when_scrolled:'sticks'},'pin_x=end pin_y=center when_scrolled=sticks'],[R,{when_scrolled:'fixed'},'when_scrolled=fixed'],
['star',{points:7},'points=7'],['polygon',{points:5,fill:V.ink},'points=5 $ink'],['ellipse',{fill:V.ink},'$ink'],['line',{width:80,stroke:'#FF0000',stroke_width:2},'w=80 stroke=#F00,2'],
[T,{text:'Hi there',font_size:18,font_weight:650,letter_spacing:-2,fill:V.ink},'18/650 -2% $ink'],[T,{text:'Hi there',italic:true,underline:true,tabular_numbers:true,text_case:'upper',line_height:22},'italic underline tabular_numbers text_case=upper line_height=22'],
[T,{text:'Hi there',width:200,text_align:'right',max_lines:2},'w=200 text_align=right max_lines=2'],[T,{text:'Hi there',text_align:'justified',list:'bullets',paragraph_spacing:6,width:90},'text_align=justified list=bullets paragraph_spacing=6 w=90'],[T,{text:'Hi there',list:'numbers',text_case:'title'},'list=numbers text_case=title'],[T,{text:'Hi there',text_align:'center',text_case:'lower',font:'No Such Font'},'text_align=center text_case=lower font="No Such Font"'],
]
const seen=new Set;const sk={rectangle:'rect'}
for(const[k,p,w,only]of cases){Object.keys(p).forEach(x=>seen.add(x));const t=k===T?' : Hi there':' : X';const nat=(await s.raw('create_layers',{layers:[{kind:k,props:{...(k===T?{}:{name:'X'}),...p}}]})).ids[0];await edit(`${sk[k]??k} ${w}${t}`);same('create '+w,norm(await get(nat)),norm(await get(g.made[0])))
{const line=(await g.look({q:`tree ${g.made[0]}`})).text.replace(/^\d+ /,'');const was=norm(await get(g.made[0]));await edit(line);same('reread '+line,was,norm(await get(g.made[0])))}
 if(only)continue;const b=(await s.raw('create_layers',{layers:[1,2].map(()=>({kind:k,props:k===T?{text:'Hi there'}:{name:'X'}}))})).ids;await s.raw('update_layers',{updates:[{id:b[0],props:p}]});await edit(`${b[1]} ${w}`);same('change '+w,norm(await get(b[0])),norm(await get(b[1])))}
// children in layouts
const L={kind:F,props:{name:'P',layout:'grid',columns:2,width:300,height:200},children:[{kind:R,props:{name:'a',cell:[1,0,1,1],width_mode:'fill',min_height:20,max_height:60}},{kind:R,props:{name:'b',absolute:true,x:7,y:8,min_width:10,max_width:90}}]};['cell','min_height','max_height','absolute','min_width','max_width','name','height_mode'].forEach(x=>seen.add(x))
const ln=(await s.raw('create_layers',{layers:[L]})).ids[0];await edit('frame 300x200 layout=grid columns=2 : P\n rect cell=1,0,1,1 w=fill min_height=20 max_height=60 : a\n rect absolute 7,8 min_width=10 max_width=90 : b');same('children',norm(await get(ln)),norm(await get(g.made[0])))
// bindings
const mk=async()=>(await s.raw('create_layers',{layers:[{kind:F,props:{name:'B',layout:'row',width:90,height:40}},{kind:T,props:{text:'t'}}]})).ids
for(const p of['width','height','gap','padding','padding_top','padding_right','padding_bottom','padding_left','radius','top_left_radius','top_right_radius','bottom_right_radius','bottom_left_radius','stroke_width','opacity','font_size','text','visible']){const a=await mk(),b=await mk();const t=['font_size','text'].includes(p)?1:0;const v=p==='text'?'say':p==='visible'?'on':'n8';if(p==='stroke_width')for(const i of[a[0],b[0]])await s.raw('update_layers',{updates:[{id:i,props:{stroke:'#000000'}}]});await s.raw('bind_variables',{bindings:[{id:a[t],property:p,variable:V[v]}]});await edit(`${b[t]} ${p}=$${v}`);same('bind '+p,norm(await get(a[t])),norm(await get(b[t])));await s.raw('bind_variables',{bindings:[{id:a[t],property:p}]});await edit(`${b[t]} ${p}=none`);same('unbind '+p,norm(await get(a[t])),norm(await get(b[t])))}
// interactions
const scr=(await s.raw('create_layers',{layers:['S1','S2'].map(x=>({kind:F,props:{name:x,width:300,height:300},children:[{kind:R,props:{name:'r1'}},{kind:R,props:{name:'r2'}}]}))})).ids;const[S1,r1,r2,S2]=scr
const tr=(kind,from,easing,duration)=>({kind,from,easing,duration});const I=[
[[{trigger:'click',actions:[{action:'navigate',target:S2,transition:tr('slide','right','in_out',300)}]}],`click navigate ${S2} slide from=right 300ms easing=in_out`],
[[{trigger:'key',key:'Escape',actions:[{action:'back'}]}],'key=Escape back'],[[{trigger:'delay',delay:800,actions:[{action:'open_link',url:'https://example.com'}]}],'delay=800 open_link https://example.com'],
[[{trigger:'hover',actions:[{action:'open_overlay',target:S2,place:'bottom',dims:false,closes_outside:false,transition:tr('move','bottom',{curve:[.2,0,0,1]},250)}]}],`hover open_overlay ${S2} place=bottom dims=false closes_outside=false move from=bottom 250ms easing=curve(0.2,0,0,1)`],
[[{trigger:'press',actions:[{action:'swap_overlay',target:S2,transition:tr('push','left',{spring:.3},200)}]}],`press swap_overlay ${S2} push from=left 200ms easing=spring(0.3)`],[[{trigger:'drag',actions:[{action:'close_overlay'}]}],'drag close_overlay'],
[[{trigger:'mouse_enter',actions:[{action:'scroll_to',target:'R2',transition:tr('smart',undefined,'linear',100)}]}],'mouse_enter scroll_to R2 smart 100ms easing=linear'],
[[{trigger:'mouse_leave',actions:[{action:'set_variable',variable:V.n8,to:'n8 + 1'},{action:'set_mode',collection:'T',mode:'Dark'}]}],'mouse_leave set_variable $n8 "n8 + 1" then set_mode T:Dark'],
[[{trigger:'click',actions:[{action:'navigate',target:S2,transition:tr('dissolve',undefined,'out',120)}]}],`click navigate ${S2} dissolve 120ms easing=out`]]
const inter=async i=>JSON.stringify((await get(i)).interactions??[]).replaceAll(`"${r1}"`,'X').replaceAll(`"${r2}"`,'X')
for(const[j,w]of I){const fix=(x,i)=>JSON.parse(JSON.stringify(x).replaceAll('"R2"',`"${i}"`));await s.raw('set_interactions',{id:r1,interactions:fix(j,r2)});await edit(`on ${r2} ${w.replace('R2',r1)}`);same('on '+w,await inter(r1),await inter(r2))
 const line=(await g.look({q:`tree ${r2}`})).text.split('\n')[1]?.trim();await s.raw('set_interactions',{id:r2,interactions:[]});if(line){const before=await inter(r1);await edit(line.replace(/^on /,`on ${r2} `));same('reread '+line,before,await inter(r2))}}
await edit(`on ${r2} none`);same('on none','[]',await inter(r2))
console.log('props not tested:',[...PROPS].filter(x=>!seen.has(x)).join(' '));console.log('parity ok',ok,'bad',bad)
