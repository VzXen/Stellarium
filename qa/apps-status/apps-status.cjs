const {chromium}=require('playwright-core');
const fs=require('fs');
const assert=(value,message)=>{if(!value)throw Error(message)};
(async()=>{
 const browser=await chromium.launch({channel:'msedge'}), results=[];
 for(const width of [360,390,430])for(const theme of ['light','dark'])for(const size of [100,125]){
  const context=await browser.newContext({viewport:{width,height:1000}});
  await context.addInitScript(({theme,size})=>{
   localStorage.setItem('stellarium.pref.ui.theme',theme);localStorage.setItem('stellarium.pref.ui.textSize',String(size));
   const apps=[{pkg:'com.cloudflare.onedotonedotonedotone',label:'1.1.1.1',category:'tools',cat:'Tools'}, {pkg:'org.media.player.with.a.very.long.package.name.for.ellipsis',label:'A very long media application name that must wrap without hitting the chevron',category:'media',cat:'Media'}, {pkg:'org.example.game',label:'Game',category:'game',cat:'Game'}];
   let cache=localStorage.getItem('qa.cache')||'22.3 MB';
   const enabled=()=>JSON.parse(localStorage.getItem('qa.enabled')||'{}');
   window.StellariumHost={snapshot:()=>JSON.stringify({root:true,available:true,prefs:{},applist:enabled(),installed:apps,device:{cache}}),telemetry:()=>JSON.stringify({root:true}),
    setAppEnabled:(pkg,on)=>{const e=enabled();if(on)e[pkg]={};else delete e[pkg];localStorage.setItem('qa.enabled',JSON.stringify(e));return true},
    setAppConfig:()=>true,setPref:()=>true,cacheSize:()=>cache,clearCache:()=>{cache='4 KB';localStorage.setItem('qa.cache',cache);return true}};
  },{theme,size});
  const page=await context.newPage();const errors=[];page.on('pageerror',e=>errors.push(e.message));
  const openApps=async()=>{await page.evaluate(()=>document.querySelector('#tabbar [data-tab=apps]').click());await page.waitForSelector('#appList [data-app]')};
  await page.goto(process.env.QA_URL||'http://127.0.0.1:8145/?onboard=0');await page.waitForSelector('html.rust-ready');await openApps();
  const appearance=await page.evaluate(()=>({theme:document.querySelector('.device').dataset.theme,scale:getComputedStyle(document.querySelector('.device')).getPropertyValue('--text-scale').trim()}));assert(appearance.theme===theme&&Number(appearance.scale)===size/100,'appearance '+JSON.stringify(appearance));
  const layout=await page.evaluate(()=>[...document.querySelectorAll('#appList [data-app]')].map(row=>{
   const rect=e=>{const r=e.getBoundingClientRect();return {left:r.left,right:r.right,top:r.top,bottom:r.bottom,width:r.width,height:r.height}};
   const main=row.querySelector('.row-main'),title=row.querySelector('.row-title'),pkg=row.querySelector('.pkg'),status=row.querySelector('.app-status'),icon=row.querySelector('.app-icon'),chev=row.querySelector('.chev');
   const s=getComputedStyle(row),m=getComputedStyle(main),p=getComputedStyle(pkg);
   return {padding:s.padding,gap:s.gap,textGap:m.gap,title:rect(title),pkg:rect(pkg),status:rect(status),icon:rect(icon),chev:rect(chev),text:status.textContent,ellipsis:p.textOverflow,nowrap:p.whiteSpace,overflow:document.documentElement.scrollWidth>innerWidth};
  }));
  for(const row of layout){assert(row.padding==='12px 16px'&&row.gap==='12px'&&row.textGap==='4px','spacing '+JSON.stringify(row));assert(!row.overflow&&row.pkg.right<=row.chev.left-11&&row.title.right<=row.chev.left-11,'overlap');assert(row.pkg.top>=row.title.bottom+3&&row.status.top>=row.pkg.bottom+3,'vertical gaps');assert(row.ellipsis==='ellipsis'&&row.nowrap==='nowrap','package ellipsis');assert(Math.abs((row.icon.top+row.icon.bottom-row.chev.top-row.chev.bottom)/2)<1,'centered icons')}
  assert(layout.some(x=>x.text==='Tools · Inactive')&&layout.some(x=>x.text==='Media · Inactive')&&layout.some(x=>x.text==='Game · Inactive'),'categories');
  for(const query of ['1.1.1.1','com.cloudflare']){await page.locator('#appSearch').fill(query);await page.waitForTimeout(100);assert(await page.locator('#appList [data-app]').count()===1,'app search '+query)}await page.locator('#appSearch').fill('');
  const target=page.locator('#appList [data-app]').filter({hasText:'1.1.1.1'});
  for(const on of [true,false]){
   await target.click();await page.waitForSelector('#serviceSwitch');
   assert(await page.locator('[data-choice=graphics],[data-choice=texture]').count()===0,'removed controls');
   await page.locator('#serviceSwitch').click();await openApps();assert((await target.innerText()).includes(on?'Tools · Active':'Tools · Inactive'),'immediate status');
   await page.reload();await page.waitForSelector('html.rust-ready');await openApps();assert((await target.innerText()).includes(on?'Tools · Active':'Tools · Inactive'),'persisted host status');
  }
  await page.evaluate(()=>document.querySelector('#tabbar [data-tab=more]').click());await page.waitForTimeout(100);
  const cache=await page.evaluate(()=>{const row=document.querySelector('[data-action=clear-cache]'),title=row.querySelector('.row-title'),value=document.querySelector('#cacheValue'),r=title.getBoundingClientRect(),v=value.getBoundingClientRect(),s=getComputedStyle(row);return {text:value.textContent,gap:v.left-r.right,center:Math.abs((r.top+r.bottom-v.top-v.bottom)/2),padding:s.padding,min:s.minHeight,valueColor:getComputedStyle(value).color,secondary:getComputedStyle(value).getPropertyValue('--text-2')}});
  assert(cache.text==='22.3 MB'&&cache.gap>=11&&cache.center<1&&cache.padding==='12px 16px'&&cache.min==='56px','cache '+JSON.stringify(cache));
  await page.locator('[data-action=clear-cache]').click();await page.locator('#modalConfirm').click();await page.waitForTimeout(100);assert(await page.locator('#cacheValue').innerText()==='4 KB','cache native remeasurement');
  await page.evaluate(()=>document.querySelector('[data-action=search]').click());
  for(const query of ['1.1.1.1','com.cloudflare']){await page.locator('#globalSearch').fill(query);await page.waitForTimeout(120);assert((await page.locator('#searchResults .search-result-title').allTextContents()).includes('1.1.1.1'),'global app search '+query)}
  for(const query of ['Graphics preset','Texture quality']){await page.locator('#globalSearch').fill(query);await page.waitForTimeout(120);const titles=await page.locator('#searchResults .search-result[data-search-index] .search-result-title').allTextContents();assert(!titles.some(t=>/Graphics preset|Texture quality/.test(t)),'obsolete search result '+JSON.stringify(titles))}
  await page.locator('.search-esc[data-close=search]').click();
  const backup={schema:'stellarium.backup',version:1,graphics:'Quality',texture:'Ultra',app_overrides:{'org.example.game':{graphics:'Balanced',texture:'High',launchBoost:'On'}}};
  await page.locator('#backupFileInput').setInputFiles({name:'legacy.json',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(backup))});
  await page.waitForSelector('#modalConfirm');const report=await page.locator('#modalLayer').innerText();assert(/restor|import/i.test(report)&&!/Could not|Invalid backup/.test(report),'legacy backup '+report);await page.locator('#modalConfirm').click();await page.waitForSelector('#modalLayer',{state:'hidden'});
  if(size===125){await page.locator('#clearCacheRow').screenshot({path:__dirname+'/cache-'+theme+'-'+width+'.png'});await openApps();await page.waitForTimeout(350);await page.screenshot({path:__dirname+'/'+theme+'-'+width+'.png',fullPage:false})}
  assert(!errors.length,'page errors '+errors.join(';'));results.push({width,theme,size,appearance,layout,cache,statusReload:true,cacheBridgeRemeasured:true,legacyBackupReport:report,searchesPassed:true,errors});await context.close();
 }
 fs.writeFileSync(__dirname+'/apps-status.json',JSON.stringify(results,null,2));await browser.close();console.log('Passed '+results.length+' configurations');
})().catch(e=>{console.error(e);process.exit(1)});
