// Each theme: name, signs, bg surface raised sunken line lineStrong ink muted accent accentInk soft onAccent warn ok
const THEMES={
susuharai:['Susuharai','煤払い','#e3d0b0','#fbf7ec','#f3ebd8','#fffdf6','#d9c8a8','#84735a','#2a2018','#5c4e3a','#27467c','#27467c','#cdd6de','#ffffff','#7a4800','#1d5e48'],
joya:['Joya','除夜','#1a100c','#241711','#33221a','#110a07','#463026','#8f7565','#f6e9d8','#c0a995','#e8623a','#ff9068','#532c1d','#1d0a04','#f2c45f','#8fcfae'],
hinoki:['Hinoki','檜','#f3e7d3','#fffaf1','#f8efdf','#ffffff','#e6d6bd','#8c7d68','#2b2219','#625646','#9a4a1c','#8e4319','#f2d9c0','#ffffff','#7a4c00','#1f6148'],
sumi:['Sumi','墨','#17181a','#1e1f22','#2a2c30','#101113','#34363b','#777b83','#eceae4','#afb1b6','#e4e0d6','#e4e0d6','#3c3e44','#17181a','#e8c060','#84cdb0'],
contrast:['High contrast','','#000000','#000000','#161616','#000000','#8a8a8a','#ffffff','#ffffff','#f0f0f0','#ffe600','#ffe600','#333000','#000000','#ffd040','#7dffb8'],
aizome:['Aizome','藍染','#0f1f42','#142a56','#1d3768','#0a1630','#2b4780','#7f97c4','#f2f5fb','#b8c6e2','#f2f5fb','#cfe0ff','#31518f','#12264f','#ffd479','#8fe0c8'],
sekitei:['Sekitei','石庭','#d8d7d0','#efeee9','#e5e4dd','#faf9f6','#c8c7be','#7a7b74','#23261f','#4b4e45','#3f5f2a','#35521f','#cdd8be','#ffffff','#6c4600','#1a5344'],
sento:['Sentō','銭湯','#bfe3ea','#f5fcfd','#e2f3f6','#ffffff','#b4d8df','#5f848d','#0f2b36','#335560','#0b6b8f','#075572','#fbe08a','#ffffff','#7b4700','#0c5847'],
shinobi:['Shinobi','忍','#12121c','#191927','#252538','#0b0b13','#313149','#77779a','#e9e8f4','#b0afc8','#d8384e','#ff8090','#43203a','#ffffff','#eec566','#80d3bd'],
gomi:['Gomi no hi','ごみの日','#f7d64a','#fffdf2','#fdf3c4','#ffffff','#ead98e','#857635','#24221a','#564e2c','#1f5fa8','#194d88','#cfe2f5','#ffffff','#7c3800','#1a5840'],
};
// The beam along the top edge of the window, for the two that take place in a temple.
const BEAM={susuharai:'linear-gradient(#8a5a33,#75492a 70%,#4d2d16 71%)',joya:'linear-gradient(#5b3521,#4a2a1b 70%,#2c170e 71%)'};
const DARK=['joya','sumi','contrast','aizome','shinobi'];
const rnd=(i,k=1)=>{const v=Math.sin(i*127.1*k+k*311.7)*43758.5453;return v-Math.floor(v)};
const N=(n,f)=>Array.from({length:n},(_,i)=>f(i)).join('');

// The picture in the title bar, 640 by 60. Plain shapes only, so Saihai's drawing code can make them.
const ART={
susuharai(){return `<path d="M60 5C150 28 240 28 330 9S520 28 640 5" stroke="#b9924a" stroke-width="7" fill="none"/><path d="M60 5C150 28 240 28 330 9S520 28 640 5" stroke="#e6cb86" stroke-width="5" stroke-dasharray="5 3" fill="none"/>
${[[168,23],[252,20],[412,17],[560,20]].map(([x,y])=>`<path d="M${x} ${y}h10l-3 8h9l-4 8h9l-6 11-2-8h-8l3-8h-8z" fill="#fffdf6" stroke="#b9a685" stroke-width=".8"/>`).join('')}
<g transform="translate(436 66) rotate(-15)"><path d="M0 0H92" stroke="#6f8a3f" stroke-width="5"/>${[18,42,66].map(x=>`<path d="M${x}-3v6" stroke="#43591f" stroke-width="1.6"/>`).join('')}<path d="M88-4l34-13q7 17 2 34z" fill="#c79a4b"/>${N(7,i=>`<path d="M90 ${-3+i}L${121+rnd(i)*3} ${-14+i*4.6}" stroke="#8d6527" stroke-width="1"/>`)}<path d="M93-6l6-2 1 16-7-2z" fill="#27467c"/></g>
${N(16,i=>`<circle cx="${80+rnd(i,4)*540}" cy="${32+rnd(i,5)*24}" r="${.8+rnd(i,6)*1.3}" fill="#7c5c34" opacity=".35"/>`)}`},
joya(){return `<defs><radialGradient id="g"><stop stop-color="#ffb060" stop-opacity=".7"/><stop offset="1" stop-color="#ff7a30" stop-opacity="0"/></radialGradient><linearGradient id="b"><stop stop-color="#3d5a4c"/><stop offset=".35" stop-color="#8fae94"/><stop offset="1" stop-color="#263c33"/></linearGradient></defs>
${[170,560].map(x=>`<circle cx="${x}" cy="27" r="62" fill="url(#g)"/><path d="M${x} 0v12" stroke="#2b1710" stroke-width="2"/><path d="M${x-11} 14h22q8 13 0 26h-22q-8-13 0-26z" fill="#f0763a"/><path d="M${x-14} 22h28M${x-15} 27h30M${x-14} 32h28" stroke="#b8441c" stroke-width="1.2"/><path d="M${x-9} 10h18v4h-18zM${x-9} 40h18v4h-18z" fill="#3a2016"/>`).join('')}
<path d="M372 5v6" stroke="#8a7a5c" stroke-width="4"/><path d="M348 52q3-40 24-42 21 2 24 42z" fill="url(#b)"/><path d="M344 51h56v5h-56z" fill="#7d9b84"/><path d="M353 30h38M351 39h42" stroke="#22362d" stroke-width="1.3"/><circle cx="364" cy="45" r="4" fill="#c4d8b9"/>
<path d="M246 40h88v9h-88z" fill="#8b5632"/><path d="M327 40h7v9h-7z" fill="#c99363"/><path d="M262 5v35M312 5v35" stroke="#c9ab7a" stroke-width="1.5"/>${N(28,i=>`<circle cx="${70+rnd(i,4)*560}" cy="${8+rnd(i,5)*50}" r="${.7+rnd(i,6)*1.1}" fill="#fff" opacity="${.3+rnd(i,7)*.5}"/>`)}`},
hinoki(){return N(13,i=>`<ellipse cx="500" cy="34" rx="${8+i*i*2.7+i*9}" ry="${3+i*5.5}" fill="none" stroke="#c08a55" stroke-width="${1+rnd(i)*1.2}" opacity="${.75-i*.045}"/>`)+`<ellipse cx="500" cy="34" rx="5" ry="2" fill="#a86f3c"/>`},
sumi(){return `<g fill="none" stroke="#dcd8cc" stroke-linecap="round">${N(15,i=>`<path d="M90 ${27+i*1.5}C210 ${4+i*2.2} 330 ${54-i*.8} ${470+rnd(i)*125} ${20+i*1.3}" stroke-width="${.7+rnd(i,2)*1.5}" opacity="${.18+rnd(i,3)*.5}"/>`)}</g>`+N(9,i=>`<circle cx="${480+rnd(i,4)*130}" cy="${12+rnd(i,5)*38}" r="${.8+rnd(i,6)*1.8}" fill="#dcd8cc" opacity=".55"/>`)},
contrast(){return ''},
aizome(){return N(9,i=>{const x=110+i*62,y=i%2?18:42;return N(4,k=>`<circle cx="${x}" cy="${y}" r="${5+k*6}" fill="none" stroke="#dfe9fb" stroke-width="${3.4-k*.7}" stroke-dasharray="${2+k*2.5} ${1.5+k}" opacity="${.85-k*.18}"/>`)+`<circle cx="${x}" cy="${y}" r="1.8" fill="#f2f5fb"/>`})},
sekitei(){const R=[[210,36,17,9],[430,30,24,12],[565,42,11,6]];return `<g stroke="#a6a599" stroke-width="1.2">${N(8,i=>`<path d="M0 ${4+i*8}H640"/>`)}</g>`+R.map(([x,y,a,b])=>`<ellipse cx="${x}" cy="${y}" rx="${a+25}" ry="${b+19}" fill="#d8d7d0"/>`+N(4,k=>`<ellipse cx="${x}" cy="${y}" rx="${a+5+k*6}" ry="${b+4+k*4.5}" fill="none" stroke="#a6a599" stroke-width="1.2"/>`)+`<path d="M${x-a} ${y+b*.6}C${x-a*.9} ${y-b} ${x-a*.2} ${y-b*1.3} ${x+a*.2} ${y-b}S${x+a} ${y-b*.2} ${x+a} ${y+b*.6}z" fill="#63645d"/><path d="M${x-a*.75} ${y-b*.25}Q${x-a*.2} ${y-b*1.35} ${x+a*.25} ${y-b*.95}L${x-a*.1} ${y-b*.1}z" fill="#8a8b83"/><path d="M${x-a*1.1} ${y+b*.7}q${a*.5}-${b*.6} ${a*1.1}-${b*.2}t${a*1.1} ${b*.2}z" fill="#5c7a3c"/>`).join('')},
sento(){return `<path d="M0 0H640V60H0z" fill="#7cc6e2"/><path d="M0 46H640V60H0z" fill="#2b8db8"/><path d="M180 47 322 8q10-4 20 0l142 39z" fill="#2c5f9e"/><path d="M283 19 322 8q10-4 20 0l39 11-15 6-12-5-14 7-16-7-14 6z" fill="#fff"/>
${[[150,19],[545,16],[455,33]].map(([x,y])=>`<path d="M${x-30} ${y+6}h60q4-7-7-8-3-9-15-6-9-6-17 2-18-2-21 12z" fill="#fff"/>`).join('')}<path d="M0 50q10-5 20 0${N(31,()=>'t20 0')}" stroke="#d8f1f8" stroke-width="1.6" fill="none"/>
${N(22,i=>`<path d="M${i*30} 0V60" stroke="#fff" stroke-width=".9" opacity=".4"/>`)}<path d="M0 30H640" stroke="#fff" stroke-width=".9" opacity=".4"/><path d="M556 38h34l-4 20h-26z" fill="#f2c01a"/><path d="M553 35h40v5h-40z" fill="#ffdf5c"/>`},
shinobi(){return `<circle cx="458" cy="25" r="23" fill="#f0e6c8"/><circle cx="443" cy="30" r="3" fill="#dccfa6"/><circle cx="473" cy="14" r="2" fill="#dccfa6"/>${N(24,i=>`<circle cx="${60+rnd(i,4)*570}" cy="${rnd(i,5)*30}" r="${.5+rnd(i,6)}" fill="#fff" opacity="${.3+rnd(i,7)*.6}"/>`)}
<path d="M40 60q44-3 64-17h130q20 14 64 17zM240 60q50-3 74-19h162q24 16 80 19zM510 60q30-3 48-16h82v16z" fill="#2d2d45"/><path d="M104 41h130v3H104zM308 40h174v3H308zM558 43h82v3h-82z" fill="#4a4a6a"/>
<path d="M441 41q0-11 9-15 8-3 15 1 8 4 8 14z" fill="#08080e"/><circle cx="457" cy="19" r="7.500" fill="#08080e"/><path d="M452 17.500h11v2.600h-11z" fill="#f0e6c8"/><path d="M449.500 14.500h15v2.400h-15z" fill="#d8384e"/><path d="M450 15q-9-7-21-2 8 0 10 3-7 0-10 4 12 0 21-3z" fill="#d8384e"/><path d="M468 12l-14 22" stroke="#77779a" stroke-width="2"/><g transform="translate(226 20) rotate(20)"><path d="M0-10 2.500-2.500 10 0 2.500 2.500 0 10-2.500 2.500-10 0-2.500-2.500z" fill="#b0afc8"/><circle r="1.600" fill="#12121c"/></g><path d="M140 15h66M156 21h48" stroke="#77779a" stroke-width="1.1" opacity=".7"/>`},
gomi(){return `<path d="M0 9q320 11 640 0" stroke="#24221a" stroke-width="1.8" fill="none"/><g transform="translate(322 -3)"><path d="M0 14q3-10 14-9l8 3-8 2q0 11-14 12l-16 5 8-9z" fill="#24221a"/><circle cx="12" cy="8.500" r="1.200" fill="#fff"/></g>
${[180,226,478,522,566].map((x,b)=>`<path d="M${x-19} 60q-8-22 14-27l-5-8q10 4 20 0l-5 8q22 5 14 27z" fill="${b%2?'#eaf3f7':'#d5e8f1'}" stroke="#7d9aa8" stroke-width="1.3"/><path d="M${x-9} 42q2 8 0 14M${x+5} 40q-2 8 2 15" stroke="#9db6c2" stroke-width="1.3" fill="none"/><path d="M${x-5} 32h10" stroke="#7d9aa8" stroke-width="2"/>`).join('')}`},
};
// kinds: program, settings, caches, logs, background, Windows, yours, not sure
const KIND_LIGHT=['#2f5fa6','#b87408','#2d8468','#7357b5','#c0532c','#6d7480','#b8407a','#918f85'],KIND_DARK=['#6fa8ea','#e9b95a','#62c4a4','#a9a0f0','#ef8d6a','#b9bcc4','#f08cb4','#8b8e98'];
