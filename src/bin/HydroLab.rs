#![windows_subsystem="windows"]
#[path="../legacy.rs"] mod legacy;
#[path="../update.rs"] mod update;
use tao::platform::windows::WindowExtWindows;
use ai706m::*;use tao::platform::windows::IconExtWindows;
use legacy::{Event as Data,ports,worker};
use std::{sync::mpsc,thread,time::Duration,path::PathBuf};
use serde_json::{json,Value};
use tao::{dpi::LogicalSize, event::{Event,WindowEvent}, event_loop::{ControlFlow,EventLoopBuilder},window::WindowBuilder};
use wry::{WebViewBuilder,WebContext,WebViewBuilderExtWindows};
enum Msg{Checked(Option<update::Release>),Command(String),Sample(Sample),Folder(PathBuf),Done(String)}
fn settings(v:&Value)->Result<Config,String>{
    let port=v["port"].as_u64().and_then(|n|u16::try_from(n).ok()).ok_or("请选择仪器串口")?;
    if port!=0 && (!ports().is_ok_and(|p|p.contains(&port))|| v["confirmed"]!=true){return Err("请刷新串口并再次确认设备".into())}
    let mode=v["mode"].as_u64().filter(|n|*n<4).ok_or("模式无效")? as usize;
    let ms=v["ms"].as_u64().filter(|n|[500,1000,2000,5000,10000,15000,30000,60000].contains(n)).ok_or("间隔无效")?;
    let number=|k:&str|v[k].as_str().and_then(|s|s.parse::<f64>().ok()).filter(|x|x.is_finite());
    let mass=if mode==0 && v["mass"]==""{0.}else{number("mass").filter(|x|*x>0.).ok_or("请填写正数试样质量（mg）")?};
    let zero=if mode==0{0.}else{number("zero").ok_or("请填写压力零点（bar）")?};
    let offset=number("offset").filter(|x|x.abs()<273.).ok_or("请核对温度偏移")?;
    let sample=v["sample"].as_str().unwrap_or_default().chars().filter(|c|!c.is_control()).take(80).collect();
    let reactor=if v["reactor"]=="2"{"2号"}else{"1号"}.into();
    Ok(Config{port,mode,ms,mass,zero,offset,sample,reactor})
}
fn main(){
    if std::env::args().any(|s|s=="--check-update"){
        std::process::exit(if update::check().is_some(){0}else{2})
    }
    let test=std::env::args().any(|s|s=="--ui-test");
    if !test&&(std::env::args().any(|s|s=="--classic"||s=="--selftest")){return legacy::classic()}
    let local=std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("HydroLab").join("Web");
    let root=if test{std::env::current_dir().unwrap().join("ui-test")}else{PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join("HydroLab")};
    let ev=EventLoopBuilder::<Msg>::with_user_event().build();
    let window=WindowBuilder::new().with_window_icon(tao::window::Icon::from_resource(1,None).ok()).with_title(concat!("HydroLab   ·   AI706M    /    ",env!("CARGO_PKG_VERSION"))).with_visible(!test)
        .with_inner_size(LogicalSize::new(1280,820)).with_min_inner_size(LogicalSize::new(890,620)).build(&ev).unwrap();
    let p=ev.create_proxy();
    let mut context=WebContext::new(Some(local));
    let html=include_str!("../studio.html").replace("/*SELFTEST*/",if test{include_str!("../uitest.js")}else{""}).replace("__VERSION__",env!("CARGO_PKG_VERSION"));
    let web=match WebViewBuilder::new_with_web_context(&mut context).with_html(html)
        .with_navigation_handler(|s|s=="about:blank"||s.starts_with("data:text/html"))
        .with_devtools(false).with_browser_accelerator_keys(false)
        .with_ipc_handler(move|req|{let _=p.send_event(Msg::Command(req.body().clone()));}).build(&window){
        Ok(w)=>w,Err(e)=>{
            if test{panic!("{e}")}
            if let Ok(exe)=std::env::current_exe(){let _=std::process::Command::new(exe).arg("--classic").spawn();}
            return
        }
    };
    let proxy=ev.create_proxy();
    let mut active:Option<(Config,mpsc::Sender<()>,bool)>=None;
    let mut history=legacy::curve::History::default();
    let mut last=root.clone();
    let mut closing=false;
    let mut checking=false;
    let mut release:Option<update::Release>=None;
    if test{thread::spawn(||{thread::sleep(Duration::from_secs(20));std::process::exit(9);});}
    ev.run(move|event,_,flow|{
        *flow=ControlFlow::Wait;
        let _keep=&window;
        let send=|data:Value|{let _=web.evaluate_script(&format!("window.receive({data});"));};
        match event{
            Event::UserEvent(Msg::Checked(info))=>{
                checking=false;
                release=info;
                if let Some(r)=&release{
                    send(json!({"release":{"tag":r.tag,"notes":r.notes,"newer":r.newer}}))
                }else{send(json!({"release":null}))}
            }
            Event::UserEvent(Msg::Command(s))=>{
                let Ok(v)=serde_json::from_str::<Value>(&s)else{return};
                match v["cmd"].as_str().unwrap_or(""){
                    "curve"=>{
                        let mode=v["mode"].as_u64().unwrap_or_default() as usize;
                        let cut=v["cut"].as_i64().unwrap_or_default();
                        match history.show(window.hwnd() as _,mode,cut,test){
                            Ok(n)=>if test{send(json!({"curveCount":n}))},
                            Err(e)=>send(json!({"error":e}))
                        }
                    }
                    "check" if !checking=>{
                        checking=true;
                        let wake=proxy.clone();
                        thread::spawn(move||{
                            let info=if test{update::parse(&serde_json::from_str(include_str!("../../latest.json")).unwrap(),true)}else{update::check()};
                            let _=wake.send_event(Msg::Checked(info));
                        });
                    }
                    "getRelease" if !test=>{
                        if let Some(r)=&release{
                            if !update::open(&r.url){send(json!({"error":"无法启动浏览器，请在 GitHub Releases 手动下载。"}))}
                        }
                    }
                    "ports"=>match ports(){
                        Ok(list)=>send(json!({"ports":list})),
                        Err(e)=>send(json!({"ports":[],"error":format!("串口枚举失败 {e}")}))
                    },
                    "open" if !test=>{
                        if std::fs::create_dir_all(&last).is_err()||std::process::Command::new("explorer.exe").arg(&last).spawn().is_err(){send(json!({"error":"无法打开数据目录"}))}
                    }
                    "start" if active.is_none()=>{
                        let c=match settings(&v){Ok(c)=>c,Err(e)=>{send(json!({"error":e,"rejected":true}));return}};
                        if test && c.port!=0{std::process::exit(8)}
                        let record=v["record"]==true;
                        if record && std::fs::create_dir_all(&root).is_err(){send(json!({"error":"无法创建数据目录","rejected":true}));return}
                        let (tx,rx)=mpsc::channel();let (out,events)=mpsc::channel();
                        let dir=record.then(||root.clone());
                        history.reset(&c);
                        active=Some((c.clone(),tx,record));
                        send(json!({"begin":true,"source":c.source(),"offset":c.offset,"mode":c.mode,"ms":c.ms,"record":record}));
                        let wake=proxy.clone();
                        thread::spawn(move||{
                            let end=worker(c,dir,rx,&out).err().unwrap_or_default();
                            let _=out.send(Data::End(end));
                        });
                        thread::spawn(move||{
                            for e in events{
                                let m=match e{
                                    Data::Point(s)=>Msg::Sample(s),Data::Saved(d)=>Msg::Folder(d),
                                    Data::End(s)=>{let _=wake.send_event(Msg::Done(s));return}
                                };
                                if wake.send_event(m).is_err(){return}
                            }
                            let _=wake.send_event(Msg::Done("采集线程意外退出".into()));
                        });
                    }
                    "stop"|"quit"=>{
                        closing=v["cmd"]=="quit";
                        if let Some((_,tx,_))=&active{let _=tx.send(());}
                        else if closing{*flow=ControlFlow::Exit}
                    }
                    "test" if test=>{std::fs::write(root.join("test.json"),s).unwrap();std::process::exit(0)}
                    _=>()
                }
            }
            Event::UserEvent(Msg::Sample(s))=>if let Some((c,_,_))=&active{
                history.push(&s);
                let mut v=s.v;v[1]+=c.offset;
                send(json!({"point":v,"t":s.at.timestamp_millis(),"wt":c.wt(s.v)}));
            },
            Event::UserEvent(Msg::Folder(f))=>{last=f;send(json!({"folder":last}));}
            Event::UserEvent(Msg::Done(e))=>{
                active=None;
                if closing&&e.is_empty(){*flow=ControlFlow::Exit}
                else{closing=false;send(json!({"end":true,"error":e}));}
            }
            Event::WindowEvent{event:WindowEvent::CloseRequested,..}=>{
                if let Some((_,stop,record))=&active{
                    if *record{send(json!({"quit":true}));}else{closing=true;let _=stop.send(());}
                }else{*flow=ControlFlow::Exit}
            }
            _=>()
        }
    });
}


