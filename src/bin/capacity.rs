use std::{env,fs,io::{Write,BufWriter}};
type Result<T> = std::result::Result<T,Box<dyn std::error::Error>>;
fn number(s:&str)->Result<f64>{
    let x=s.parse::<f64>()?;
    if !x.is_finite(){return Err("non-finite input".into())}
    Ok(x)
}
fn main()->Result<()>{
    let a:Vec<_>=env::args().collect();
    if a.len()!=7 && a.len()!=11{return Err("capacity data.csv out.csv tpd|des|abs|comp mass_mg zero_bar_or_comp_row limit_C_or_all [pipe small large R]".into())}
    let mode=a[3].as_str();
    let mass=number(&a[4])?;
    let zero=number(&a[5])?;
    let [pipe,small,large,r]=if a.len()==11 {
        [number(&a[7])?,number(&a[8])?,number(&a[9])?,number(&a[10])?]
    }else{[13.1,75.1,872.7,8.314]};
    if [pipe,small,large,r,mass].iter().any(|v|*v<=0.){return Err("invalid device or mass".into())}
    let limit=if mode=="tpd"{number(&a[6])?}else if a[6]=="all"{f64::INFINITY}else{return Err("use all outside TPD".into())};
    let txt=fs::read_to_string(&a[1])?;
    let mut lines=txt.lines();
    if lines.next()!=Some("line,Time,Room_C,LP_bar,HP_bar,Reactor_C"){return Err("expected ai706m data.csv".into())}
    let mut data=Vec::new();
    for line in lines {
        let f:Vec<_>=line.split(',').collect();
        if f.len()!=6{return Err("invalid row".into())}
        let row=[number(f[2])?,number(f[3])?,number(f[4])?,number(f[5])?];
        if row[0]<=-273.15 || row[3]<=-273.15{return Err("invalid temperature".into())}
        data.push((f[0].parse::<usize>()?,row));
    }
    if data.is_empty(){return Err("empty".into())}
    let base=if mode=="comp" {
        if zero<1. || zero.fract()!=0. || zero>data.len() as f64 || data.iter().any(|x|x.1[1]>=5.){return Err("check reference row and LP range".into())}
        zero as usize-1
    }else{0};
    let mut end=0;
    for i in 1..data.len(){if data[i].1[3]>data[end].1[3]{end=i}}
    let mut rows=Vec::new();
    for (i,&(line,[temp,lp,hp,t])) in data.iter().enumerate(){
        if mode=="tpd" && i>end{break}
        let ta=temp+273.15;
        let tr=t+273.15;
        let (dp,vol)=match mode{
            "abs"=>(zero-hp,small),
            "comp"=>{
                let [_,l,h,_]=data[base].1;
                let loss=large*(lp-l).max(0.)/ta;
                (if i<base{0.}else{h-hp-loss/(pipe/tr+small/ta)},small)
            }
            "des"|"tpd"=>(lp-zero,small+large),
            _=>return Err("unknown mode".into())
        };
        let p=dp.max(0.);
        let x=20000.*p*pipe/(r*tr*mass);
        let y=20000.*p*vol/(r*ta*mass);
        if !(x+y).is_finite(){return Err("overflow".into())}
        rows.push((line,t,p,x,y,x+y));
    }
    let peak=rows.iter().copied().reduce(|a,b|if b.5>a.5{b}else{a}).unwrap();
    rows.retain(|v|v.1<=limit);
    if rows.is_empty(){return Err("empty range".into())}
    let start=if matches!(mode,"tpd"|"des"){rows.iter().position(|v|v.2>0.).unwrap_or(0).saturating_sub(1)}else{0};
    let mut w=BufWriter::new(fs::File::create_new(&a[2])?);
    writeln!(w,"line,Reactor_C,delta_bar,H2_LP_wt,H2_HP_wt,H2_total_wt,plot_wt,mode,mass_mg,zero_bar_or_ref_row,pipe_ml,small_ml,large_ml,R,limit")?;
    for &(line,t,p,x,y,total) in &rows[start..]{
        let plot=if mode=="tpd" && peak.1>=150. && peak.1<=limit && line>=peak.0{peak.5}else{total};
        writeln!(w,"{line},{t},{p},{x},{y},{total},{plot},{mode},{mass},{zero},{pipe},{small},{large},{r},{}",a[6])?;
    }
    w.flush()?;
    Ok(())
}
