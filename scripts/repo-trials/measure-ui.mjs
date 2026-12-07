import {pathToFileURL} from 'node:url';
import {chromium} from 'playwright';
import {createServer} from 'vite';
import {writeFile} from 'node:fs/promises';

export async function browserForTest() {
  if (!process.env.YCS_CHROMIUM_MODULE) return chromium.launch();
  const {default: executable} = await import(process.env.YCS_CHROMIUM_MODULE);
  return chromium.launch({executablePath: await executable.executablePath(), args: [...executable.args.filter(a=>!a.startsWith('--use-gl')&&!a.startsWith('--use-angle')&&a!=='--in-process-gpu'),'--disable-gpu','--use-gl=disabled']});
}

export async function measure(root, file) {
  const server = await createServer({root, logLevel:'error', server:{host:'127.0.0.1',port:1434,strictPort:true}});
  await server.listen();
  const browser = await browserForTest();
  try {
    const page = await browser.newPage({viewport:{width:1366,height:768}});
    await page.goto('http://127.0.0.1:1434/scripts/workflow-app.html');
    await page.getByLabel('Janela de projeto',{exact:true}).waitFor();
    await page.evaluate(()=>document.fonts.ready);
    const results = {};
    for (const [width,height] of [[1366,768],[1600,1000]]) {
      await page.setViewportSize({width,height});
      await page.waitForTimeout(180);
      results[width] = await page.evaluate(()=>{
        const areas = ['.topbar','.transport','.workspace-modes','.workspace-heading','.daw-project-toolbar','.daw-record-bar','.daw-arrangement > .ycs-tools','.daw-info-summary','.daw-arrangement > .music-muted'];
        const groups = {};
        for(const selector of areas){
          const el=document.querySelector(selector);
          const buttons=el ? [...el.querySelectorAll('button')].filter(b=>b.checkVisibility({checkVisibilityCSS:true}) && !b.closest('[hidden]') && (!b.closest('details') || b.closest('details').open)) : [];
          const words=buttons.map(b=>b.innerText.trim()).filter(Boolean).join(' ').match(/[\p{L}\p{N}]+/gu)||[];
          groups[selector]={buttons:buttons.length,words:words.length};
        }
        const lane=document.querySelector('.daw-arrangement-scroll').getBoundingClientRect();
        const dock=document.querySelector('.workspace-bottom-holder')?.getBoundingClientRect();
        return {groups,visible_button_words:Object.values(groups).reduce((sum,g)=>sum+g.words,0),buttons:Object.values(groups).reduce((sum,g)=>sum+g.buttons,0),timeline_px:Math.round(Math.min(lane.bottom,dock?.top??innerHeight,innerHeight)-lane.top)};
      });
    }
    await writeFile(file,JSON.stringify(results,null,2)+'\n');
  } finally {await browser.close();await server.close();}
}
if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) await measure(process.argv[2],process.argv[3]);
