use serde_json::Value;
use std::{ffi::c_void,ptr::{null,null_mut}};
use windows_sys::Win32::{Networking::WinHttp::*,UI::Shell::ShellExecuteW};
pub const CURRENT:&str=env!("CARGO_PKG_VERSION");

fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain(Some(0)).collect()}
struct Handle(*mut c_void);
impl Handle {
    fn take(p:*mut c_void)->Option<Self>{(!p.is_null()).then_some(Self(p))}
}
impl Drop for Handle{
    fn drop(&mut self){if !self.0.is_null(){unsafe{WinHttpCloseHandle(self.0);}}}
}
// A new, short-lived HTTPS session for each check. No lab data or credentials.
fn get(host:&str,path:&str)->Option<Value>{
    unsafe{
        let session=Handle::take(WinHttpOpen(wide("HydroLab-Desktop").as_ptr(),WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,null(),null(),0))?;
        if WinHttpSetTimeouts(session.0,3000,4000,4000,4500)==0{return None}
        let con=Handle::take(WinHttpConnect(session.0,wide(host).as_ptr(),443,0))?;
        let req=Handle::take(WinHttpOpenRequest(con.0,wide("GET").as_ptr(),wide(path).as_ptr(),null(),null(),null(),WINHTTP_FLAG_SECURE|WINHTTP_FLAG_REFRESH))?;
        if WinHttpSendRequest(req.0,null(),0,null(),0,0,0)==0||WinHttpReceiveResponse(req.0,null_mut())==0{return None}
        let mut status=0u32;let mut len=4;
        if WinHttpQueryHeaders(req.0,WINHTTP_QUERY_STATUS_CODE|WINHTTP_QUERY_FLAG_NUMBER,null(),(&mut status as *mut u32).cast(),&mut len,null_mut())==0||status!=200{return None}
        let mut data=vec![];
        let mut buf=[0u8;8192];
        loop{
            let mut n=0;
            if WinHttpReadData(req.0,buf.as_mut_ptr().cast(),8192,&mut n)==0{return None}
            if n==0{break}
            data.extend_from_slice(&buf[..n as usize]);
            if data.len()>524288{return None}
        }
        serde_json::from_slice(&data).ok()
    }
}
fn version(s:&str)->Option<[u32;3]>{
    let mut iter=s.split('.');
    let mut parts=[0u32;3];
    for p in &mut parts{
        let t=iter.next()?;
        if !t.bytes().all(|b|b.is_ascii_digit())||t.len()>1&&t.starts_with('0'){return None}
        *p=t.parse().ok()?;
    }
    iter.next().is_none().then_some(parts)
}
#[derive(Debug,Clone)]
pub struct Release{pub tag:String,pub notes:String,pub url:String,pub newer:bool}
pub fn parse(v:&Value,mirror:bool)->Option<Release>{
    if v["draft"]!=false||v["prerelease"]!=false{return None}
    let tag=v["tag_name"].as_str()?;
    let latest=version(tag.strip_prefix('v')?)?;
    let asset=format!("HydroLab-{}.exe",&tag[1..]);
    let url=if mirror{
        format!("https://raw.githubusercontent.com/Alantedx/HydroLab/{tag}/portable/{asset}")
    }else{
        let expected=format!("https://github.com/Alantedx/HydroLab/releases/download/{tag}/{asset}");
        if v["assets"].as_array()?.iter().any(|a|a["browser_download_url"]==expected&&a["state"]=="uploaded"){expected}
        else{format!("https://github.com/Alantedx/HydroLab/releases/tag/{tag}")}
    };
    Some(Release{tag:tag.into(),notes:v["body"].as_str().filter(|t|!t.trim().is_empty()).unwrap_or("此版本未提供改动说明。").chars().take(12000).collect(),url,newer:latest>version(CURRENT)?})
}
pub fn check()->Option<Release>{
    get("api.github.com","/repos/Alantedx/HydroLab/releases/latest").and_then(|v|parse(&v,false))
        .or_else(||get("raw.githubusercontent.com","/Alantedx/HydroLab/main/latest.json").and_then(|v|parse(&v,true)))
}
pub fn open(url:&str)->bool{
    unsafe{ShellExecuteW(null_mut(),wide("open").as_ptr(),wide(url).as_ptr(),null(),null(),1) as usize>32}
}
#[cfg(test)]mod tests{
    use super::*;
    use serde_json::json;
    #[test]fn numeric_order(){assert!(version("0.10.0")>version("0.9.9"));assert!(version("1.0.0")>version("0.99.1"))}
    #[test]fn invalid(){for t in ["0.1","1.2.3-beta","1.2.3/other","https://example.org","1.0.00"]{assert!(version(t).is_none())}}
    #[test]fn trusted_links(){
        let mut v=json!({"tag_name":"v1.2.3","draft":false,"prerelease":false,"assets":[{"browser_download_url":"https://bad.example/x","state":"uploaded"}]});
        let r=parse(&v,false).unwrap();assert!(r.newer);assert!(r.url.ends_with("/tag/v1.2.3"));
        v["prerelease"]=json!(true);assert!(parse(&v,true).is_none());
        v["prerelease"]=json!(false);v["draft"]=json!(true);assert!(parse(&v,false).is_none())
    }
    #[test]fn manifest(){let v:Value=serde_json::from_str(include_str!("../latest.json")).unwrap();let r=parse(&v,true).unwrap();assert_eq!(r.tag,format!("v{CURRENT}"));assert!(!r.newer)}
}
