use std::{fs,io::{self, Write},path::Path};
fn decode(b:&[u8])->Result<(i16,i16,f64),String>{
 if b.len()<8{return Err("回包不足 8 字节".into())}
 let raw=i16::from_le_bytes([b[0],b[1]]);
 let dp=i16::from_le_bytes([b[6],b[7]]);
 if !(0..=6).contains(&dp){return Err(format!("小数位 {dp} 超出原型支持范围"))}
 Ok((raw,dp,raw as f64/10f64.powi(dp.into())))
}
fn frame(s:&str)->Result<String,String>{
 let bytes=s.split_whitespace().map(|x| if x.len()==2 && x.bytes().all(|v|v.is_ascii_hexdigit()){u8::from_str_radix(x,16).map_err(|_|"非法字节")}else{Err("需要两位十六进制字节")}).collect::<Result<Vec<_>,_>>()?;
 let (r,d,v)=decode(&bytes)?;
 Ok(format!("{r},{d},{v},{}",s.split_whitespace().collect::<Vec<_>>().join(" ")))
}
fn row(s:&str)->Result<String,String>{
 let mut f=s.split_whitespace().collect::<Vec<_>>();
 if f.len()!=5{return Err("需要时间及四个数值".into())}
 let t=f.remove(0);
 if t.contains(':'){
 let parts=t.split(':').collect::<Vec<_>>();
 if parts.len()!=3 || parts.iter().any(|x|x.is_empty()||!x.bytes().all(|c|c.is_ascii_digit())) || parts[1..].iter().any(|x|x.parse::<u32>().unwrap_or(60)>=60){return Err("无效时刻".into())}
 }else if !t.bytes().all(|x|x.is_ascii_digit()||x==b'.') || !t.parse::<f64>().is_ok_and(f64::is_finite){return Err("无法识别时间".into())}
 let vals=f.iter().map(|x|x.parse::<f64>().ok().filter(|v|v.is_finite()).map(|v|v.to_string()).ok_or("非数值或非有限值")).collect::<Result<Vec<_>,_>>()?;
 Ok(format!("{t},{}",vals.join(",")))
}
fn convert(path:&Path)->Result<std::path::PathBuf,String>{
 let b=fs::read(path).map_err(|e|e.to_string())?;
 let s=String::from_utf8_lossy(&b);
 let hex=path.extension().is_some_and(|e|e.eq_ignore_ascii_case("hex"));
 let mut start=hex;
 let mut csv=String::from(if hex{"line,raw_i16,decimal_places,unadjusted,bytes\r\n"}else{"line,Time,Room_C,LP_bar,HP_bar,Reactor_C\r\n"});
 let mut count=0;
 for (i,l) in s.trim_start_matches('\u{feff}').lines().enumerate(){
 let l=l.trim();
 if l.is_empty(){continue}
 if !start {start=l.contains("Time")&&l.contains("LP")&&l.contains("HP");continue}
 let r=if hex{frame(l)}else{row(l)}.map_err(|e|format!("第 {} 行：{e}",i+1))?;
 csv.push_str(&format!("{},{r}\r\n",i+1)); count+=1;
 }
 if count==0{return Err("未找到数据，请检查 Time、LP、HP 表头或回包格式".into())}
 let mut dir=path.as_os_str().to_os_string();dir.push(".analysis");
 let dir=std::path::PathBuf::from(dir);
 fs::create_dir(&dir).map_err(|e|format!("无法新建结果目录（已有结果不会覆盖）：{e}"))?;
 fs::write(dir.join("data.csv"),&csv).map_err(|e|e.to_string())?;
 if !hex{fs::write(dir.join("view.html"),include_str!("view.html").replace("__ROWS__",csv.split_once('\n').unwrap().1.trim())).map_err(|e|e.to_string())?}
 Ok(dir)
}
fn main(){
 let mut args=std::env::args_os().skip(1).collect::<Vec<_>>();
 let interactive=args.is_empty();
 if interactive{print!("AI706M 离线分析 · 请输入或拖入 TXT / HEX 文件，按回车确认\n> ");io::stdout().flush().unwrap();let mut s=String::new();io::stdin().read_line(&mut s).unwrap();args.push(s.trim().trim_matches('"').into())}
 let mut failed=false;
 for a in args{match convert(Path::new(&a)){Ok(d)=>println!("结果已保存至 {}",d.display()),Err(e)=>{failed=true;eprintln!("{}：{e}",Path::new(&a).display())}}}
 if interactive{println!("回车退出");let _=io::stdin().read_line(&mut String::new());}
 if failed{std::process::exit(1)}
}
#[cfg(test)]mod tests{
use super::*;
#[test]fn signed(){for i in i16::MIN..=i16::MAX{let [l,h]=i.to_le_bytes();assert_eq!(decode(&[l,h,0,0,0,0,2,0]).unwrap().2,i as f64/100.)}}
#[test]fn bad(){for s in ["00","00 00 00 00 00 00 FF FF","GG 00 00 00 00 00 00 00"]{assert!(frame(s).is_err())}}
#[test]fn record(){assert_eq!(row("12:00:00 22 0.123 10.1 -3").unwrap(),"12:00:00,22,0.123,10.1,-3");for s in ["0 1 NaN 2 3","0 1 2 3","10:60:00 1 2 3 4"]{assert!(row(s).is_err())}}
}
