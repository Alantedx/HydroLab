use ai706m::*;
use std::io::{Read,Write,Result};
struct Sim{bytes:Vec<u8>,sent:Vec<u8>}
impl Read for Sim{
    fn read(&mut self,out:&mut[u8])->Result<usize>{
        let n=out.len().min(self.bytes.len()).min(3);
        out[..n].copy_from_slice(&self.bytes[..n]);
        self.bytes.drain(..n);
        Ok(n)
    }
}
impl Write for Sim{
    fn write(&mut self,x:&[u8])->Result<usize>{self.sent.extend(x);Ok(x.len())}
    fn flush(&mut self)->Result<()>{Ok(())}
}
fn device()->Sim{
    let mut bytes=vec![];
    for (a,pv,dp) in [(1i16,130i16,1i16),(2,1444,1),(3,137,3),(4,-2,2)]{
        for w in [pv,a,0,dp,pv+2*a+dp]{bytes.extend(w.to_le_bytes());}
    }
    Sim{bytes,sent:vec![]}
}
#[test] fn four_read_only_requests_and_fragmented_replies(){
    let mut d=device();
    let (v,trace)=scan(&mut d).unwrap();
    assert_eq!(v,[13.,144.4,0.137,-0.02]);
    assert_eq!(trace.len(),80);
    assert_eq!(d.sent,[129,129,82,12,0,0,83,12,130,130,82,12,0,0,84,12,131,131,82,12,0,0,85,12,132,132,82,12,0,0,86,12]);
}
#[test] fn corrupt_response(){
    let mut d=device();d.bytes[12]^=1;
    assert!(scan(&mut d).unwrap_err().contains("CH2"));
    assert_eq!(d.sent.len(),16);
}
#[test] fn lost_connection(){
    let mut d=device();d.bytes.truncate(23);
    assert!(scan(&mut d).unwrap_err().contains("CH3"));
    assert_eq!(d.sent.len(),24);
}
#[test] fn validate_status_and_scaling(){
    assert!(decode(1,&[0,0,0,0,0,16,0,0,1,16]).is_err());
    assert!(decode(1,&[0,0,0,0,0,0,7,0,8,0]).is_err());
    assert_eq!(decode(1,&[255,255,0,0,0,0,0,0,0,0]).unwrap(),-1.);
}
#[test] fn tpd_end_and_absorption(){
    let mut c=Config{port:0,ms:500,mass:175.,zero:0.,mode:1,offset:0.,reactor:"1".into(),sample:"test".into()};
    let v=[15.5,454.,0.141,0.13];
    assert!((c.wt(v).unwrap()-6.399152541056209).abs()<1e-12);
    c.mode=3;
    assert_eq!(c.wt(v),Some(0.));
    c.zero=0.3;
    assert!(c.wt(v).unwrap()>0.);
    c.mode=0;
    assert_eq!(c.wt(v),None);
}

