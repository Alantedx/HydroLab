use std::{fs::{File,OpenOptions},io::{self,Read,Write},os::windows::{fs::OpenOptionsExt,io::AsRawHandle},time::{Duration,Instant},thread};
use windows_sys::Win32::Devices::Communication::*;
use chrono::{DateTime,Local};

pub fn request(a:u8)->[u8;8]{
    [128+a,128+a,0x52,12,0,0,0x52+a,12]
}
fn word(b:&[u8],i:usize)->u16{u16::from_le_bytes([b[i],b[i+1]])}
pub fn decode(a:u8,b:&[u8;10])->Result<f64,String>{
    let sum=(0..8).step_by(2).fold(a as u16,|v,i|v.wrapping_add(word(b,i)));
    if sum!=word(b,8){return Err("校验错误".into())}
    if b[5]&16!=0{return Err("仪表超量程".into())}
    let dp=word(b,6);
    if dp>6{return Err("小数位异常".into())}
    Ok((word(b,0) as i16) as f64/10f64.powi(dp.into()))
}
pub fn open_port(port:u16)->io::Result<File>{
    let f=OpenOptions::new().read(true).write(true).share_mode(0).open(format!(r"\\.\COM{port}"))?;
    unsafe {
        let h=f.as_raw_handle();
        let mut d=DCB::default();
        d.DCBlength=size_of::<DCB>() as u32;
        if GetCommState(h,&mut d)==0{return Err(io::Error::last_os_error())}
        d.BaudRate=9600; d.ByteSize=8; d.Parity=0; d.StopBits=0; d._bitfield=1;
        let t=COMMTIMEOUTS{ReadTotalTimeoutConstant:400,WriteTotalTimeoutConstant:400,..Default::default()};
        if SetCommState(h,&d)==0 || SetCommTimeouts(h,&t)==0 || PurgeComm(h,PURGE_RXCLEAR)==0 {
            return Err(io::Error::last_os_error())
        }
    }
    Ok(f)
}
pub fn scan(bus:&mut (impl Read+Write))->Result<([f64;4],String),String>{
    let mut data=[0.;4];
    let mut trace=String::new();
    for a in 1..=4u8 {
        let msg=request(a);
        bus.write_all(&msg).map_err(|e|format!("CH{a} 请求失败 {e}"))?;
        let mut b=[0u8;10];
        let start=Instant::now();
        let mut n=0;
        while n<10 {
            let k=bus.read(&mut b[n..]).map_err(|e|format!("CH{a} 读取失败 {e}"))?;
            if k==0 || start.elapsed()>Duration::from_millis(800){return Err(format!("CH{a} 回包超时 / 已收 {n} 字节"))}
            n+=k;
        }
        data[(a-1) as usize]=decode(a,&b).map_err(|e|format!("CH{a} {e} {b:02X?}"))?;
        for byte in b { trace.push_str(&format!("{byte:02X}")) }
        if a!=4{thread::sleep(Duration::from_millis(25))}
    }
    Ok((data,trace))
}
#[derive(Clone,Debug)]
pub struct Config{
    pub port:u16,pub ms:u64,pub mass:f64,pub zero:f64,pub offset:f64,
    pub mode:usize,pub sample:String,pub reactor:String,
}
pub const MODES:[&str;4]=["仅记录","TPD","放氢","吸氢"];
impl Config {
    pub fn source(&self)->String{if self.port==0{"模拟".into()}else{format!("COM{}",self.port)}}
    pub fn wt(&self,[room,t,lp,hp]:[f64;4])->Option<f64>{
        if self.mode==0||self.mass<=0.||room<=-273.15||t+self.offset<=-273.15{return None}
        let (p,v)=if self.mode==3{(self.zero-hp,75.1)}else{(lp-self.zero,75.1+872.7)};
        let p=p.max(0.);
        let x=20000.*p*13.1/(8.314*(273.15+(t+self.offset))*self.mass);
        let y=20000.*p*v/(8.314*(273.15+room)*self.mass);
        (x+y).is_finite().then_some(x+y)
    }
}
#[derive(Clone)]
pub struct Sample{pub at:DateTime<Local>,pub v:[f64;4],pub trace:String}
pub fn demo(t:f64)->Sample{
    let x=t/55.;
    let v:[f64;4]=[22.+0.4*x.sin(),45.+355.*(1.-(-x).exp()),0.14/(1.+(5.-4.*x).exp()),0.11+0.02*(x*3.).sin()];
    let v=std::array::from_fn(|i|{let k=[10.,10.,1000.,100.][i];(v[i]*k).round()/k});
    Sample{at:Local::now(),v,trace:String::new()}
}
pub struct Log{raw:File,csv:File,pub path:std::path::PathBuf}
impl Log{
    pub fn new(root:&std::path::Path,c:&Config)->io::Result<Self>{
        let path=root.join(format!("{}_{}",c.source(),Local::now().format("%Y%m%d_%H%M%S_%3f")));
        std::fs::create_dir(&path)?;
        let mut raw=File::create_new(path.join("data.txt"))?;
        let mut csv=File::create_new(path.join("details.csv"))?;
        let mut meta=File::create_new(path.join("settings.txt"))?;
        let m=if c.mass==0.{String::new()}else{c.mass.to_string()};
        let info=format!("数据源 {}\r\n样品名称: {}\r\n试样重量(mg): {}\r\n反应器编号: {}\r\n实验日期: {}\r\n",c.source(),c.sample,m,c.reactor,Local::now().format("%Y/%m/%d %H:%M:%S"));
        write!(meta,"{info}模式 {}  零点 {} bar  温度偏移 {} ℃  目标间隔 {} ms\r\n体积 mL 13.1 / 75.1 / 872.7  R 8.314\r\nTXT 为原始未偏移值。CSV 含修正温度和即时估算，非峰后平台。\r\n",MODES[c.mode],c.zero,c.offset,c.ms)?;
        write!(raw,"{info}Time          室温(℃)      LP(bar)       HP(bar)      反应器(℃)\r\n")?;
        write!(csv,"source,time,room_C,reactor_raw_C,LP_bar,HP_bar,reactor_adjusted_C,estimate_wt_pct,rx_ch1_to_ch4_hex\r\n")?;
        Ok(Self{raw,csv,path})
    }
    pub fn append(&mut self,c:&Config,s:&Sample)->io::Result<()>{
        let [room,t,lp,hp]=s.v;
        let wt=c.wt(s.v).map(|v|v.to_string()).unwrap_or_default();
        write!(self.raw,"{}      {:<13} {:<13} {:<13} {}\r\n",s.at.format("%H:%M:%S"),room,lp,hp,t)?;
        write!(self.csv,"{},{},{room},{t},{lp},{hp},{},{wt},{}\r\n",c.source(),s.at.to_rfc3339_opts(chrono::SecondsFormat::Millis,true),t+c.offset,s.trace)?;
        self.raw.sync_data()?;
        self.csv.sync_data()
    }
}


