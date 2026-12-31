
#[path="curve.rs"] pub mod curve;
use ai706m::*;
use std::{ptr::{null,null_mut},time::{Instant,Duration},thread,cell::RefCell,sync::mpsc::{self,Receiver,Sender},collections::VecDeque,path::PathBuf};
use windows_sys::Win32::{Foundation::*,Graphics::Gdi::*,System::LibraryLoader::GetModuleHandleW,UI::{WindowsAndMessaging::*,Input::KeyboardAndMouse::EnableWindow}};
fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain(Some(0)).collect()}
pub enum Event{Point(Sample),End(String),Saved(PathBuf)}
struct Run{cmd:Sender<()>,events:Receiver<Event>,join:Option<thread::JoinHandle<()>>}
impl Drop for Run{fn drop(&mut self){let _=self.cmd.send(());}}
pub fn worker(c:Config,root:Option<PathBuf>,stop:Receiver<()>,out:&Sender<Event>)->Result<(),String>{
    let mut port=if c.port==0{None}else{Some(open_port(c.port).map_err(|e|format!("COM{} 无法打开 · {e}",c.port))?)};
    let mut log=None;
    let clock=Instant::now();
    let period=Duration::from_millis(c.ms);
    loop{
        if stop.try_recv().is_ok(){return Ok(())}
        let now=Instant::now();
        let s=match &mut port{
            None=>demo(clock.elapsed().as_secs_f64()),
            Some(f)=>{let (v,trace)=scan(f)?;Sample{at:chrono::Local::now(),v,trace}}
        };
        if let Some(path)=&root{
            if log.is_none(){
                let f=Log::new(path,&c).map_err(|e|format!("创建失败 {e}"))?;
                let _=out.send(Event::Saved(f.path.clone()));
                log=Some(f)
            }
            log.as_mut().unwrap().append(&c,&s).map_err(|e|format!("写盘中止，请检查末行 · {e}"))?;
        }
        if out.send(Event::Point(s)).is_err(){return Ok(())}
        if !matches!(stop.recv_timeout(period.saturating_sub(now.elapsed())),Err(mpsc::RecvTimeoutError::Timeout)){return Ok(())}
    }
}
#[derive(Default)]
struct App{
    curve:curve::History,
    version_rx:Option<Receiver<Option<crate::update::Release>>>,update:Option<crate::update::Release>,
    run:Option<Run>,config:Option<Config>,history:VecDeque<Sample>,count:u64,
    status:String,dir:PathBuf,last:Option<PathBuf>,font:HFONT,record:bool,stopping:bool,
}
thread_local!{static APP:RefCell<App>=RefCell::new(App::default());}
unsafe fn font(size:i32,bold:bool)->HFONT{
    CreateFontW(-size,0,0,0,if bold{600}else{400},0,0,0,1,0,0,5,0,wide("Microsoft YaHei UI").as_ptr())
}
unsafe fn label(h:HWND,id:i32,s:&str){SetWindowTextW(GetDlgItem(h,id),wide(s).as_ptr());}
unsafe fn val(h:HWND,id:i32)->String{
    let mut buf=[0u16;512];
    let n=GetWindowTextW(GetDlgItem(h,id),buf.as_mut_ptr(),512);
    String::from_utf16_lossy(&buf[..n as usize]).trim().to_string()
}
unsafe fn combo(h:HWND,id:i32)->usize{SendMessageW(GetDlgItem(h,id),CB_GETCURSEL,0,0) as usize}
unsafe fn control(h:HWND,id:i32,x:i32,y:i32,w:i32,s:&str,f:HFONT){
    let (class,style,height)=if id>=20{("BUTTON",BS_PUSHBUTTON as u32,36)}else if s.contains('|'){("COMBOBOX",CBS_DROPDOWNLIST as u32|WS_VSCROLL,300)}else{("EDIT",WS_BORDER|ES_AUTOHSCROLL as u32,28)};
    let child=CreateWindowExW(0,wide(class).as_ptr(),wide(s).as_ptr(),style|WS_VISIBLE|WS_CHILD|WS_TABSTOP,x,y,w,height,h,id as _,GetModuleHandleW(null()),null());
    SendMessageW(child,WM_SETFONT,f as usize,1);
    if class=="COMBOBOX"{
        for item in s.split('|'){SendMessageW(child,CB_ADDSTRING,0,wide(item).as_ptr() as isize);}
        SendMessageW(child,CB_SETCURSEL,0,0);
    }
    if class=="EDIT"{SendMessageW(child,0x00c5,80,0);}
}
unsafe fn dialog(h:HWND,s:&str,flags:u32)->i32{
    MessageBoxW(h,wide(s).as_ptr(),wide("HydroLab  ·  AI706M").as_ptr(),flags)
}
pub fn ports()->Result<Vec<u16>,u32>{
    let mut buf=vec![0u32;64];
    loop{
        let mut n=0;
        let rc=unsafe{windows_sys::Win32::Devices::Communication::GetCommPorts(buf.as_mut_ptr(),buf.len() as u32,&mut n)};
        match rc{
            ERROR_SUCCESS=>{
                buf.truncate(n as usize);
                buf.sort_unstable();buf.dedup();
                return Ok(buf.into_iter().filter_map(|v|u16::try_from(v).ok()).filter(|v|*v>0).collect())
            }
            ERROR_FILE_NOT_FOUND|ERROR_NO_MORE_ITEMS=>return Ok(vec![]),
            ERROR_MORE_DATA if n as usize>buf.len() && n<=65536=>buf.resize(n as usize,0),
            e=>return Err(e)
        }
    }
}
unsafe fn populate(h:HWND,items:Result<Vec<u16>,u32>)->String{
    let boxh=GetDlgItem(h,2);
    let prev=val(h,2);
    SendMessageW(boxh,CB_RESETCONTENT,0,0);
    SendMessageW(boxh,CB_ADDSTRING,0,wide("请选择").as_ptr() as isize);
    let mut index=0;
    let msg=match items{
        Ok(list) if list.is_empty()=>"未发现串口 · 接好设备再点「刷新」，或选择模拟仪器。".to_string(),
        Ok(list)=>{
            for port in &list{
                let name=format!("COM{port}");
                let i=SendMessageW(boxh,CB_ADDSTRING,0,wide(&name).as_ptr() as isize);
                if name==prev && i>0{index=i as usize;}
            }
            format!("检测到 {} 个串口 · 请核对仪器对应的 COM 号，再点「传感器实时状态」。仅列出端口，未探测设备。",list.len())
        }
        Err(code)=>format!("无法列出串口（Windows 错误 {code}），请检查驱动后刷新。")
    };
    SendMessageW(boxh,CB_SETCURSEL,index,0);
    msg
}
impl App{
    unsafe fn init(&mut self,h:HWND){
        self.font=font(16,false);
        if !std::env::args().any(|v|v=="--selftest"){self.check_version(h);}
        self.dir=std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_else(||PathBuf::from(".")).join("HydroLab");
        for (id,x,y,w,s) in [
            (1,38,130,138,"串口仪器|模拟仪器"),(24,183,125,67,"刷新"),
            (2,38,192,105,"请选择|"),(3,150,192,100,"1|0.5|2|5|10|15|30|60"),
            (4,38,254,212,""),(5,38,316,98,"1号|2号"),(6,150,316,100,"0.0"),
            (7,38,378,212,"仅记录|TPD|放氢|吸氢"),(8,38,440,98,""),(9,150,440,100,""),
            (26,38,494,80,"曲线预览"),(20,124,494,126,"传感器实时状态"),(21,38,542,102,"开始记录"),
            (25,473,15,222,"最新版本 · 检查中"),(22,148,542,102,"停止"),(23,38,590,212,"打开数据目录"),
            (10,858,266,157,"最近 100 点|最近 600 点|最近 3600 点")
        ]{control(h,id,x,y,w,s,self.font)}
        self.status=populate(h,ports());self.update(h);
    }
    unsafe fn update(&self,h:HWND){
        EnableWindow(GetDlgItem(h,26),(combo(h,7)!=0) as _);
        for i in [1,2,3,4,5,6,7,8,9,20,21,22,24]{
            EnableWindow(GetDlgItem(h,i),if (i==2||i==24)&&combo(h,1)==1{0}else if i==22{(self.run.is_some()&&!self.stopping) as _}else{self.run.is_none() as _});
        }
        InvalidateRect(h,null(),0);
    }
    unsafe fn settings(&self,h:HWND)->Result<Config,&'static str>{
        let port=if combo(h,1)==1{0}else{
            let v=val(h,2).to_ascii_uppercase();
            v.trim_start_matches("COM").parse::<u16>().ok().filter(|&p|p>0).ok_or("请在列表中选定仪器串口。若没有对应端口，请连接设备后刷新。")?
        };
        let mode=combo(h,7);
        let number=|i|val(h,i).parse::<f64>().ok().filter(|v|v.is_finite());
        let offset=number(6).filter(|v|v.abs()<273.).ok_or("请核对温度偏移")?;
        let mass=if mode==0&&val(h,8).is_empty(){0.}else{number(8).filter(|v|*v>0.).ok_or("计算需要正数试样质量（mg）")?};
        let zero=if mode==0{0.}else{number(9).ok_or("计算需要明确填写压力零点（bar）")?};
        Ok(Config{port,ms:[1000,500,2000,5000,10000,15000,30000,60000][combo(h,3)],mass,zero,mode,offset,sample:val(h,4),reactor:val(h,5)})
    }
    unsafe fn start(&mut self,h:HWND,record:bool){
        if self.run.is_some(){return}
        let c=match self.settings(h){Ok(v)=>v,Err(e)=>{dialog(h,e,MB_ICONWARNING);return}};
        if c.port!=0 && !ports().is_ok_and(|v|v.contains(&c.port)){
            self.status=populate(h,ports());self.update(h);dialog(h,"端口已变化，请重新核对选择。",MB_ICONWARNING);return
        }
        if c.port!=0 && dialog(h,&format!("即将向 {} 的地址 1–4 发送 AIBUS 读取请求。\n请确认端口连接 AI706M，且原软件已释放串口。\n尚未实机验证，不能用于安全监测或控制。继续？",c.source()),MB_YESNO|MB_DEFBUTTON2|MB_ICONWARNING)!=IDYES{return}
        if record && std::fs::create_dir_all(&self.dir).is_err(){dialog(h,"无法创建数据目录",MB_ICONERROR);return}
        if record{self.last=None;}self.record=record;self.status="等待四路回包".into(); self.curve.reset(&c);self.history.clear();self.count=0;self.config=Some(c.clone());
        let (cmd,rx)=mpsc::channel();let (tx,events)=mpsc::channel();
        let root=record.then(||self.dir.clone());
        let join=thread::spawn(move||{
            let msg=worker(c,root,rx,&tx).err().unwrap_or_default();
            let _=tx.send(Event::End(msg));
        });
        self.run=Some(Run{cmd,events,join:Some(join)});
        self.update(h);
    }
    unsafe fn check_version(&mut self,h:HWND){
        let(tx,rx)=mpsc::channel();
        self.version_rx=Some(rx);
        label(h,25,"最新版本 · 检查中");
        thread::spawn(move||{let _=tx.send(crate::update::check());});
    }
    unsafe fn tick(&mut self,h:HWND){
        if let Some(checked)=self.version_rx.as_ref().and_then(|rx|rx.try_recv().ok()){
            self.version_rx=None;
            self.update=checked;
            label(h,25,&self.update.as_ref().map(|r|format!("最新版本 {}",r.tag)).unwrap_or_else(||"检查失败 · 点击重试".into()));
        }
        while let Some(r)=&self.run{
            let ev=match r.events.try_recv(){
                Ok(v)=>v,Err(mpsc::TryRecvError::Empty)=>break,
                Err(_)=>Event::End("采集线程已退出".into())
            };
            match ev{
                Event::Saved(p)=>self.last=Some(p),
                Event::Point(s)=>{
                    self.status.clear();
                    if let (Some(last),Some(cfg))=(self.history.back(),&self.config){
                        let elapsed=(s.at-last.at).num_milliseconds();
                        if elapsed>cfg.ms as i64+150 {self.status=format!("采样间隔偏长 · 实际 {elapsed} ms / 目标 {} ms · 请核对 CSV",cfg.ms);}
                    }
                    self.curve.push(&s);self.count+=1;
                    if self.history.len()==3600{self.history.pop_front();}
                    self.history.push_back(s);
                }
                Event::End(e)=>{
                    self.run=None;self.stopping=false;
                    self.status=if e.is_empty(){"已停止 · 显示最后记录".into()}else{format!("已中止 · {e}")};
                    self.update(h);
                }
            }
            InvalidateRect(h,null(),0);
        }
    }
    unsafe fn stop(&mut self,h:HWND){
        if let Some(r)=&self.run{self.stopping=true;let _=r.cmd.send(());self.update(h)}
    }
}


const BG:u32=0xf7f5f1;
const INK:u32=0x362616;
const DIM:u32=0x776757;
const TEAL:u32=0x686f00;
const WHITE:u32=0xffffff;
const W:i32=1060;
const H:i32=694;
unsafe fn fill(d:HDC,x:i32,y:i32,w:i32,h:i32,col:u32){
    let b=CreateSolidBrush(col);
    FillRect(d,&RECT{left:x,top:y,right:x+w,bottom:y+h},b);
    DeleteObject(b);
}
unsafe fn txt(d:HDC,x:i32,y:i32,s:&str,size:i32,col:u32){
    let f=font(size.abs(),size<0);
    let old=SelectObject(d,f);
    SetTextColor(d,col);
    let u=wide(s);
    TextOutW(d,x,y,u.as_ptr(),(u.len()-1) as i32);
    SelectObject(d,old);DeleteObject(f);
}
impl App{
    unsafe fn draw(&self,h:HWND,d:HDC){
        SetBkMode(d,TRANSPARENT as i32);
        fill(d,0,0,W,H,BG);
        fill(d,0,0,W,66,INK);
        fill(d,23,18,6,30,0xb3cc38);
        txt(d,42,13,"HydroLab",-26,WHITE);
        txt(d,197,22,"AI706M   /   储氢性能采集",16,0xe4dfbf);
        let c=self.config.as_ref();
        let tag=if c.is_none(){"等待选择"}else if self.stopping{"正在停止"}else if self.run.is_none(){"已停止"}else if self.record{"正在记录"}else{"实时查看 · 不保存"};
        let src=c.map(Config::source).unwrap_or_default();
        txt(d,750,20,&format!("{src}   /   {tag}"),-17,0xa6e36a);
        fill(d,18,82,254,562,WHITE);
        for (x,y,s) in [(38,99,"数据源"),(38,165,"电脑串口"),(150,165,"间隔 / 秒"),(38,227,"试样名称"),(38,289,"反应器"),(150,289,"温度偏移 / ℃"),(38,351,"计算模式"),(38,413,"质量 / mg"),(150,413,"零点 / bar")]{
            txt(d,x,y,s,15,DIM);
        }
        let s=self.history.back();
        let v=s.map(|a|a.v);
        let wt=s.and_then(|s|c.and_then(|c|c.wt(s.v)));
        fill(d,290,82,750,163,WHITE);
        txt(d,311,99,"即时容量估算   /   wt%",16,DIM);
        txt(d,310,124,&wt.map_or("—".into(),|v|format!("{v:.4}")),-38,TEAL);
        txt(d,312,183,&c.map_or(String::new(),|c|format!("{}  ·  反应器 {}",MODES[c.mode],c.reactor)),16,INK);
        txt(d,312,210,"未做峰后处理",14,DIM);
        fill(d,526,101,1,122,BG);
        txt(d,553,100,"完整采样组",15,DIM);
        txt(d,552,127,&self.count.to_string(),-29,INK);
        txt(d,553,174,"最近采样时间",15,DIM);
        txt(d,553,199,&s.map_or("—".into(),|p|p.at.format("%H:%M:%S%.3f").to_string()),-18,INK);
        fill(d,741,101,1,122,BG);
        txt(d,762,100,"管路 / 小室 / 大室  ·  mL",15,DIM);
        txt(d,762,130,"13.1  /  75.1  /  872.7",-19,INK);
        txt(d,762,175,"9600  ·  8N1  ·  地址 1–4",15,DIM);
        txt(d,762,201,"仅供核对，未经实机验证",15,0x2456ad);
        txt(d,292,267,"通道趋势",-19,INK);
        txt(d,407,271,"各图独立缩放   /   横轴按采样顺序",14,DIM);
        let n=self.history.len().min([100,600,3600].get(combo(h,10)).copied().unwrap_or(100));
        let offset=c.map_or(0.,|c|c.offset);
        for (j,(name,color,unit,dec)) in [("室温",TEAL,"℃",1),("反应器 · 含偏移",0x235bc4,"℃",1),("低压 LP · 5 bar",0xc66526,"bar",3),("高压 HP · 200 bar",0xa45479,"bar",2)].into_iter().enumerate(){
            let x=290+382*(j%2) as i32;
            let y=306+175*(j/2) as i32;
            fill(d,x,y,368,163,WHITE);
            fill(d,x+15,y+18,5,16,color);
            txt(d,x+29,y+13,&format!("CH{}  {name}",j+1),15,INK);
            let adj=if j==1{offset}else{0.};
            let reading=v.map_or("—".into(),|r|format!("{:.dec$} {unit}",r[j]+adj));
            txt(d,x+208,y+8,&reading,-23,color);
            for k in 0..3{fill(d,x+17,y+58+k*34,334,1,0xf2efea)}
            if n>0{
                let vals=self.history.iter().skip(self.history.len()-n).map(|s|s.v[j]+adj);
                let lo=vals.clone().fold(f64::INFINITY,f64::min);
                let hi=vals.clone().fold(f64::NEG_INFINITY,f64::max);
                let pen=CreatePen(PS_SOLID,2,color);
                let old=SelectObject(d,pen);
                for (i,z) in vals.enumerate(){
                    let xx=x+18+((i*330)/n.saturating_sub(1).max(1)) as i32;
                    let yy=y+126-if hi>lo{((z-lo)/(hi-lo)*68.) as i32}else{34};
                    if i==0{MoveToEx(d,xx,yy,null_mut());}else{LineTo(d,xx,yy);}
                    if i+1==n{fill(d,xx-3,yy-3,6,6,color);}
                }
                SelectObject(d,old);DeleteObject(pen);
                txt(d,x+17,y+135,&format!("最低  {lo:.dec$}      最高  {hi:.dec$}"),14,DIM);
            }
        }
        let status=if self.status.is_empty(){
            if self.record{format!("记录目录   {}",self.last.as_ref().map_or(String::new(),|p|p.display().to_string()))}
            else{"查看传感器实时状态时不保存数据。停止后可调整设置，再点「开始记录」。".into()}
        }else{self.status.clone()};
        txt(d,20,658,&status,15,if status.starts_with("已中止"){0x2536b1}else{INK});
    }
}
unsafe extern "system" fn proc(h:HWND,msg:u32,w:usize,l:isize)->isize{
    if !matches!(msg,WM_CREATE|WM_PAINT|WM_COMMAND|WM_TIMER|WM_CLOSE|WM_DESTROY|WM_ERASEBKGND){return DefWindowProcW(h,msg,w,l)}
    if msg==WM_ERASEBKGND{return 1}
    if msg==WM_DESTROY{PostQuitMessage(0);return 0}
    APP.with(|state|{
        let Ok(mut a)=state.try_borrow_mut()else{if msg==WM_PAINT{ValidateRect(h,null());}return 0};
        match msg{
            WM_CREATE=>{a.init(h);SetTimer(h,1,100,None);}
            WM_TIMER=>a.tick(h),
            WM_COMMAND=>match w&65535{
                1 if w>>16==CBN_SELCHANGE as usize && a.run.is_none()=>{
                    a.status=if combo(h,1)==1{"模拟仪器 · 不访问串口，点击「传感器实时状态」或「开始记录」。".into()}else{populate(h,ports())};
                    a.update(h);
                }
                24 if a.run.is_none()=>{a.status=populate(h,ports());a.update(h);}
                7 if w>>16==CBN_SELCHANGE as usize=>a.update(h),
                26 if combo(h,7)!=0=>{
                    if let Err(e)=a.curve.show(h,combo(h,7),chrono::Local::now().timestamp_millis(),false){
                        a.status=e.into();a.update(h);
                    }
                }
                20=>a.start(h,false),21=>a.start(h,true),22=>a.stop(h),
                25 if a.version_rx.is_none()=>{
                    if let Some(r)=&a.update{
                        let msg=format!("当前版本 v{}    最新版本 {}\n\n{}\n\n是否获取该版本？",crate::update::CURRENT,r.tag,r.notes);
                        if dialog(h,&msg,MB_YESNO|MB_DEFBUTTON2)==IDYES{crate::update::open(&r.url);}
                    }else{a.check_version(h);}
                }
                23=>{
                    let _=std::fs::create_dir_all(&a.dir);
                    let path=a.last.as_ref().unwrap_or(&a.dir);
                    if std::process::Command::new("explorer.exe").arg(path).spawn().is_err(){dialog(h,&path.display().to_string(),0);}
                }
                10=>{InvalidateRect(h,null(),0);}
                _=>()
            },
            WM_PAINT=>{
                let mut ps=PAINTSTRUCT::default();
                let dst=BeginPaint(h,&mut ps);
                let d=CreateCompatibleDC(dst);
                let b=CreateCompatibleBitmap(dst,W,H);
                let old=SelectObject(d,b);
                a.draw(h,d);
                BitBlt(dst,0,0,W,H,d,0,0,SRCCOPY);
                SelectObject(d,old);DeleteObject(b);DeleteDC(d);EndPaint(h,&ps);
            }
            WM_CLOSE=>{
                if a.run.is_some()&&a.record&&dialog(h,"正在记录。停止并退出？",MB_YESNO|MB_DEFBUTTON2)!=IDYES{return 0}
                if let Some(mut r)=a.run.take(){
                    let _=r.cmd.send(());
                    if let Some(j)=r.join.take(){let _=j.join();}
                    for e in r.events.try_iter(){if let Event::End(err)=e{if !err.is_empty(){dialog(h,&err,MB_ICONERROR);}}}
                }
                KillTimer(h,1);DestroyWindow(h);DeleteObject(a.font);
            }
            _=>()
        }
        0
    })
}
pub fn classic(){unsafe{
    let class=wide("HydroLab031");
    let module=GetModuleHandleW(null());
    let wc=WNDCLASSW{lpfnWndProc:Some(proc),hInstance:module,lpszClassName:class.as_ptr(),hCursor:LoadCursorW(null_mut(),IDC_ARROW),..Default::default()};
    RegisterClassW(&wc);
    let style=WS_CAPTION|WS_SYSMENU|WS_MINIMIZEBOX|WS_CLIPCHILDREN;
    let mut rect=RECT{left:0,top:0,right:W,bottom:H};
    AdjustWindowRect(&mut rect,style,0);
    let width=rect.right-rect.left;let height=rect.bottom-rect.top;
    let h=CreateWindowExW(0,class.as_ptr(),wide(concat!("HydroLab ",env!("CARGO_PKG_VERSION")," · AI706M 兼容界面")).as_ptr(),style,((GetSystemMetrics(SM_CXSCREEN)-width)/2).max(0),((GetSystemMetrics(SM_CYSCREEN)-height)/2).max(0),width,height,null_mut(),null_mut(),module,null());
    if h.is_null(){return}
    if std::env::args().nth(1).as_deref()==Some("--selftest"){self_test(h);return}

    ShowWindow(h,SW_SHOW);
    let mut m=MSG::default();
    while GetMessageW(&mut m,null_mut(),0,0)>0{
        if IsDialogMessageW(h,&m)==0{TranslateMessage(&m);DispatchMessageW(&m);}
    }
}}
unsafe fn self_test(h:HWND){
    APP.with(|a|a.borrow_mut().dir=std::env::current_dir().unwrap().join("sim-test"));
    assert_eq!(combo(h,2),0);
    assert!(APP.with(|a|a.borrow().run.is_none()&&a.borrow().settings(h).is_err()));
    populate(h,Ok(vec![3,6,17]));
    SendMessageW(GetDlgItem(h,2),CB_SETCURSEL,3,0);
    assert_eq!(APP.with(|a|a.borrow().settings(h).unwrap().port),17);
    populate(h,Ok(vec![17]));
    assert_eq!(val(h,2),"COM17");
    populate(h,Ok(vec![6]));
    assert_eq!(combo(h,2),0);
    populate(h,Ok(vec![]));
    assert_eq!(combo(h,2),0);
    SendMessageW(GetDlgItem(h,1),CB_SETCURSEL,1,0);
    SendMessageW(h,WM_COMMAND,1|((CBN_SELCHANGE as usize)<<16),0);
    label(h,4,"模拟验证");
    label(h,8,"175");label(h,9,"0");
    SendMessageW(GetDlgItem(h,7),CB_SETCURSEL,1,0);
    SendMessageW(GetDlgItem(h,3),CB_SETCURSEL,1,0);
    SendMessageW(h,WM_COMMAND,21,0);
    for _ in 0..17{thread::sleep(Duration::from_millis(100));SendMessageW(h,WM_TIMER,1,0);}
    SendMessageW(h,WM_COMMAND,22,0);
    for _ in 0..10{thread::sleep(Duration::from_millis(30));SendMessageW(h,WM_TIMER,1,0);}
    APP.with(|a|{
        let mut a=a.borrow_mut();
        assert!(a.curve.show(h,1,i64::MAX,true).unwrap()>=3);
        assert!(a.count>=3&&a.run.is_none()&&a.last.is_some()&&a.config.as_ref().unwrap().mode==1);
        let dc=GetDC(h);let buf=CreateCompatibleDC(dc);let b=CreateCompatibleBitmap(dc,W,H);
        let old=SelectObject(buf,b);
        assert_eq!(combo(h,2),0);
        assert_eq!(val(h,1),"模拟仪器");
        assert_eq!(val(h,7),"TPD");
        a.history.clear();
        for i in 0..100{a.history.push_back(demo(i as f64));}
        a.count=100;
        a.draw(h,buf);
        assert_eq!(GetPixel(buf,5,5),INK);
        for id in [1,2,3,4,5,6,7,8,9,10,20,21,22,23]{
            let child=GetDlgItem(h,id);
            let mut r=RECT::default();GetWindowRect(child,&mut r);
            let mut pt=POINT{x:r.left,y:r.top};ScreenToClient(h,&mut pt);
            let saved=SaveDC(buf);
            SetViewportOrgEx(buf,pt.x,pt.y,null_mut());
            SendMessageW(child,WM_PRINTCLIENT,buf as usize,12);
            RestoreDC(buf,saved);
        }
        SelectObject(buf,old);
        let mut bi=BITMAPINFO::default();
        bi.bmiHeader.biSize=size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth=W;bi.bmiHeader.biHeight=-H;
        bi.bmiHeader.biPlanes=1;bi.bmiHeader.biBitCount=32;
        let mut pixels=vec![0u8;(W*H*4) as usize];
        GetDIBits(dc,b,0,H as u32,pixels.as_mut_ptr().cast(),&mut bi,DIB_RGB_COLORS);
        if std::env::var_os("HYDROLAB_RENDER").is_some(){std::fs::write(a.last.as_ref().unwrap().join("test.bgra"),pixels).unwrap();}
        DeleteObject(b);DeleteDC(buf);ReleaseDC(h,dc);
    });
    SendMessageW(h,WM_CLOSE,0,0);
}

