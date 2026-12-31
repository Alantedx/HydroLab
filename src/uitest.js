if($('preview').textContent.trim()!=='传感器实时状态')throw Error('button');
if(!$('curve').disabled)throw Error('record-only');
let curveCount=0;
let oldReceive=window.receive,checks=0,prevLayout=four;
window.receive=m=>{
 oldReceive(m);
 if(m.curveCount)curveCount=m.curveCount;
 if(m.point){
  const old=series[0],num=total,t0=first;
  $('four').click(); mouse=[123,45];plot();
  if(!four||$('tip').hidden||$('tip').querySelectorAll('.between').length!==4)throw Error('four');
  $('one').click();if(four||$('tabs').hidden)throw Error('one');
  $('tabs').children[2].click();mouse=[56,32];plot();
  if($('tip').querySelectorAll('.between').length!==2)throw Error('pressure');
  $('tabs').children[0].click();$('four').click();
  if(total===num&&series[0]===old&&series.length===num&&first===t0&&active&&recording)checks++;
  if(total===3)$('curve').click();
  if(total===6)$('stop').click()
 }
 if(m.end&&checks>=6&&folder&&$('wt').textContent!=='—'){
   if(curveCount!==3)throw Error('snapshot');
   layout(prevLayout);
   if(info?.tag!=='v__VERSION__')throw Error('release');
   $('latest').click();if(!$('releaseBox').open||!$('changes').textContent.includes('传感器实时状态'))throw Error('notes');
   $('dismiss').click();
   window.receive({release:{tag:'v9.9.9',newer:true,notes:'<img> 安全显示'}});
   $('latest').click();
   if($('changes').children.length||$('latest').textContent!=='v9.9.9'||$('acquire').textContent!=='获取最新版')throw Error('update');
   $('dismiss').click();window.receive({release:null});
   if($('latest').textContent!=='点击重试')throw Error('retry');
   post({cmd:'test',updates:true,curveCount,total,folder,wt:$('wt').textContent,checks,err:m.error})
 }
};
$('tools').open=true;$('sim').click();$('interval').value=500;$('mode').selectedIndex=1;$('mode').onchange();$('mass').value='175';$('zero').value='0';$('sample').value='切换测试';$('record').click();
