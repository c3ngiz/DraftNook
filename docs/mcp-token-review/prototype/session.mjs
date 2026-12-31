import fs from 'node:fs';import{connect,Gateway}from'./gateway.mjs';import{tools,instructions}from'./catalog.mjs'
import{createRequire}from'node:module';import path from'node:path'
const bench=path.resolve(import.meta.dirname,'../../../examples/mcp-benchmark');const{get_encoding}=createRequire(bench+'/package.json')('tiktoken')

const e=get_encoding('o200k_base'),n=t=>e.encode_ordinary(typeof t==='string'?t:JSON.stringify(t)).length
const s=connect({url:process.env.DRAFTNOOK_URL,token:process.env.DRAFTNOOK_TOKEN});const g=new Gateway(s);const log=[];const A=(bench+'/assets')
const img=b=>{const d=Buffer.from(b,'base64');const w=d.readUInt32BE(16),h=d.readUInt32BE(20);return{w,h,t:Math.ceil(w/28)*Math.ceil(h/28)}}
async function call(task,name,args){const r=await g.call(name,args);log.push({task,name,args,sent:n({name,arguments:args}),got:n(r.text),image:r.images.map(img),error:!!r.error,text:r.text});if(r.error&&task!=='T7')console.log('ERR',task,r.text.slice(0,700));return r.text}
const norm=x=>{const y=structuredClone(x);(function w(z){delete z.id;(z.children||[]).forEach(w)})(y);return y};const get=id=>s.raw('get_layers',{id,depth:12,compact:false})
const T1=fs.readFileSync(import.meta.dirname+'/alto.txt','utf8').trimEnd()
await call('T1','edit',{script:T1+'\nshot 1',dir:A})
// identical to the native screen?
const sc=JSON.parse(fs.readFileSync(bench+'/scene.json','utf8'));const nat=(await s.raw('create_scene',{dir:A,...sc})).ids[0];const a=norm(await get('1')),b=norm(await get(nat));let diff=0,cnt=0;(function w(x,y,p){cnt++;const f=z=>{const{children,...r}=z;return JSON.stringify(r)};if(f(x)!==f(y)){if(diff++<6)console.log('T1 diff',p,'\n ',f(x).slice(0,300),'\n ',f(y).slice(0,300))}(x.children||[]).forEach((c,i)=>w(c,(y.children||[])[i]??{},p+'/'+i))})(a,b,'');console.log('T1 layers',cnt,'different',diff);await s.raw('delete_layers',{ids:[nat]})
await g.edit({script:'frame 1400,0 layout=row padding=8,16 #132E45 : Btn\n text #FFF : Button\nframe 1400,100 layout=row gap=8 : Actions\nframe 1400,300,400,800 #FFF : Next\nframe 1400,1200,320,400 #FFF radius=16 stroke=#E1E6E9 : Card\n text 16,$1 14/400 #132E45 : $2\n'+Array.from({length:11},(_,i)=>` * ${16+i*32}|Stop ${i+1}`).join('\n')});const m=g.made;const[btn,lab,row,next,card]=m;const st=m.slice(5);console.log('setup',m.length,btn,lab,row,next,card,st.join())
await call('T2','edit',{script:'replace Zürich HB => Zürich Flughafen\nshot 1'})
await call('T3','look',{q:`tree ${card}`});await call('T3','edit',{script:`${st.slice(0,3)} #107758\n${st.slice(3,6)} 18/700\nshot ${card}`})
await call('T4','look',{q:'help components'});await call('T4','edit',{script:`component ${btn}\nprop ${lab} text Label\nin ${row}\n instance ${btn} Label=Save\n instance ${btn} Label=Cancel\n instance ${btn} Label=Delete\nshot ${row}`})
const names=['bg','surface','ink','muted','accent','line','success','warning'],L=['#F4F6F7','#FFF','#132E45','#52647A','#FF562C','#E1E6E9','#107758','#B45309'],D=['#0B1520','#132E45','#FFF','#A9B6C4','#FF7A57','#2A4258','#5FD3A8','#F2B366']
await call('T5','look',{q:'help variables'});await call('T5','edit',{script:`vars Theme Light,Dark\n${names.map((x,i)=>` ${x} ${L[i]}|${D[i]}`).join('\n')}\n1 $bg\n2 $surface\n3 $ink\n4 $muted\n5 $ink\n6 $muted\n7 $accent\n9 $ink\ndup 1 1300,0 mode=Theme:Dark @dark\nshot @dark`.replace(' @dark\nshot @dark','')})
const copy=/copy (\d+) of/.exec(log.at(-1).text)?.[1];await call('T5','look',{q:`shot ${copy}`})
await call('T6','look',{q:'help prototype'});await call('T6','edit',{script:`on ${st[0]} click navigate ${next} slide from=right 300ms\nflow 1 : Main`})
await call('T7','edit',{script:`${row} align_x=middle`});await call('T7','edit',{script:`${row} align_x=center`})
await call('READ','look',{q:'tree 1 depth=4'});await call('CHECK','look',{q:`check ${copy}`});await call('COLORS','look',{q:`check ${copy} colors`})
const cat=n({tools:tools.map(({annotations,...t})=>t)}),ins=n(instructions);const T={};for(const l of log){const t=T[l.task]??={calls:0,sent:0,got:0,image:0,shots:''};t.calls++;t.sent+=l.sent;t.got+=l.got;for(const i of l.image){t.image+=i.t;t.shots+=`${i.w}x${i.h} `}}
console.log('catalog',cat,'instructions',ins);console.table(T);let x=0,y=0,z=0,c=0;for(const k of['T1','T2','T3','T4','T5','T6','T7']){x+=T[k].sent;y+=T[k].got;z+=T[k].image;c+=T[k].calls}console.log('session',cat+ins+x+y,'sent',x,'got',y,'calls',c,'image',z)
for(const l of log)console.log('\n['+l.task+'] '+l.sent+'/'+l.got+'\n'+l.text.slice(0,l.task==='T3'?1100:l.task==='READ'?1500:700))

