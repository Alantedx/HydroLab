use super::*;

#[derive(Default)]
pub struct History {
    config: Option<Config>,
    rows: Vec<(i64, f64, Option<f64>)>,
}
struct Curve {
    mode: usize,
    points: Vec<(f64,f64)>,
    caption: String,
}
impl History {
    pub fn reset(&mut self,c:&Config){
        self.rows.clear();
        self.config=Some(c.clone());
    }
    pub fn push(&mut self,s:&Sample){
        if let Some(c)=self.config.as_ref().filter(|c|c.mode!=0){
            self.rows.push((s.at.timestamp_millis(),s.v[1]+c.offset,c.wt(s.v)));
        }
    }
    fn snapshot(&self,mode:usize,cut:i64)->Result<Curve,&'static str>{
        let c=self.config.as_ref().filter(|c|c.mode==mode&&mode!=0).ok_or("请在所选计算模式下启动传感器实时状态或开始记录。")?;
        let n=self.rows.iter().rposition(|r|r.0<=cut).map_or(0,|i|i+1);
        let mut rows=&self.rows[..n];
        if n==0{return Err("请等待第一组完整数据后再预览。")}
        if rows.windows(2).any(|w|w[0].0>w[1].0){return Err("采样时间倒退，请检查系统时钟。")}
        let stamp=chrono::DateTime::from_timestamp_millis(rows[n-1].0).ok_or("采样时间无效")?.with_timezone(&chrono::Local);
        if mode==1 {
            // First maximum ends the heating branch, even if the sample later cools.
            let mut end=0;
            for i in 1..n{if rows[i].1>rows[end].1{end=i}}
            rows=&rows[..=end];
        }
        if rows.iter().any(|r|r.2.is_none()){return Err("温度或计算值无效，无法生成曲线。")}
        if mode!=3{
            let start=rows.iter().position(|r|r.2.unwrap()>0.).unwrap_or(0).saturating_sub(1);
            rows=&rows[start..];
        }
        let mut points=Vec::with_capacity(rows.len()+2);
        let mut peak=0;
        if mode==1{
            for i in 1..rows.len(){if rows[i].2>rows[peak].2{peak=i}}
            if rows[0].1>150.{
                // Only endpoints are needed for the horizontal baseline.
                points.extend([(150.,0.),(rows[0].1.floor(),0.)]);
            }
        }
        for (i,&(t,temp,y)) in rows.iter().enumerate(){
            let x=if mode==1{temp}else{(t-rows[0].0) as f64/60000.};
            let value=if mode==1&&rows[peak].1>=150.&&i>=peak{rows[peak].2}else{y};
            points.push((x,value.unwrap()));
        }
        let caption=format!("{}   ·   截至 {}   ·   采集 {} 点   ·   {} mg   ·   零点 {} bar   ·   {}",c.source(),stamp.format("%H:%M:%S%.3f"),n,c.mass,c.zero,c.sample);
        Ok(Curve{mode,points,caption})
    }
    pub fn show(&self,parent:HWND,mode:usize,cut:i64,test:bool)->Result<usize,&'static str>{
        let curve=self.snapshot(mode,cut)?;
        let count=curve.points.len();
        unsafe{
            let class=wide("HydroLabCurve");
            let module=GetModuleHandleW(null());
            RegisterClassW(&WNDCLASSW{lpfnWndProc:Some(curve_proc),hInstance:module,lpszClassName:class.as_ptr(),hCursor:LoadCursorW(null_mut(),IDC_ARROW),style:CS_HREDRAW|CS_VREDRAW,..Default::default()});
            let title=wide(&format!("HydroLab   /   {}曲线预览",MODES[mode]));
            let w=920.min(GetSystemMetrics(SM_CXSCREEN)-40);
            let h=600.min(GetSystemMetrics(SM_CYSCREEN)-80);
            let win=CreateWindowExW(0,class.as_ptr(),title.as_ptr(),WS_OVERLAPPEDWINDOW,CW_USEDEFAULT,CW_USEDEFAULT,w,h,parent,null_mut(),module,null());
            if win.is_null(){return Err("无法创建曲线窗口")}
            SetWindowLongPtrW(win,GWLP_USERDATA,Box::into_raw(Box::new(curve)) as isize);
            if test{
                let dc=GetDC(win);
                render(win,dc);
                ReleaseDC(win,dc);
                DestroyWindow(win);
            }else{
                ShowWindow(win,SW_SHOW);
                UpdateWindow(win);
            }
        }
        Ok(count)
    }
}
unsafe extern "system" fn curve_proc(h:HWND,msg:u32,w:WPARAM,l:LPARAM)->LRESULT{
    match msg{
        WM_PAINT=>{
            let mut ps=PAINTSTRUCT::default();
            let dc=BeginPaint(h,&mut ps);
            render(h,dc);
            EndPaint(h,&ps);
            return 0
        }
        WM_NCDESTROY=>{
            let ptr=SetWindowLongPtrW(h,GWLP_USERDATA,0) as *mut Curve;
            if !ptr.is_null(){drop(Box::from_raw(ptr));}
        }
        _=>{}
    }
    DefWindowProcW(h,msg,w,l)
}
unsafe fn render(win:HWND,dc:HDC){
    let Some(c)=(GetWindowLongPtrW(win,GWLP_USERDATA) as *const Curve).as_ref() else{return};
    let mut r=RECT::default();
    GetClientRect(win,&mut r);
    let (w,h)=(r.right,r.bottom);
    if w<=0||h<=0{return}
    let d=CreateCompatibleDC(dc);
    let bitmap=CreateCompatibleBitmap(dc,w,h);
    let old=SelectObject(d,bitmap);
    SetBkMode(d,TRANSPARENT as i32);
    fill(d,0,0,w,h,WHITE);
    fill(d,0,0,w,78,INK);
    txt(d,24,10,&format!("{}  /  曲线预览",MODES[c.mode]),-22,WHITE);
    txt(d,24,45,&c.caption,15,0xe4dfbf);
    let tpd=c.mode==1;
    let mut lo=c.points[0].0;
    let mut hi=lo;
    let mut ymax=0f64;
    for &(x,y) in &c.points{lo=lo.min(x);hi=hi.max(x);ymax=ymax.max(y)}
    let (last_x,last_y)=*c.points.last().unwrap();
    let ytitle=if c.mode==3{"吸氢量"}else{"放氢量"};
    txt(d,24,94,&format!("{ytitle}  (wt%)"),-17,INK);
    txt(d,w-304,94,&format!("曲线末值   {last_y:.5} wt%"),-18,TEAL);
    if ymax==0.{ymax=1.}
    if hi==lo{hi=lo+1.}
    let (x0,y0,dx,dy)=(96,h-74,(w-158).max(1),(h-214).max(1));
    for i in 0..=5{
        let y=y0-i*dy/5;
        fill(d,x0,y,dx,1,if i==0{DIM}else{0xede7df});
        txt(d,12,y-10,&format!("{:.5}",ymax*(i as f64/5.)),14,DIM);
        let x=x0+i*dx/5;
        let v=lo+(hi-lo)*i as f64/5.;
        txt(d,x-18,y0+10,&format!("{v:.3}"),14,DIM);
    }
    txt(d,w/2-62,h-36,if tpd{"反应器温度 (℃)"}else{"经过时间 (min)"},16,INK);
    let project=|x:f64,y:f64|(x0+((x-lo)/(hi-lo)*dx as f64).round() as i32,y0-(y/ymax*dy as f64).round() as i32);
    let pen=CreatePen(PS_SOLID,3,TEAL);
    let prev=SelectObject(d,pen);
    // Send batches to GDI, sharing the boundary point between batches.
    let mut batch=Vec::with_capacity(4096);
    for &(x,y) in &c.points{
        let (a,b)=project(x,y);
        let p=POINT{x:a,y:b};
        batch.push(p);
        if batch.len()==4096{
            Polyline(d,batch.as_ptr(),batch.len() as i32);
            batch.clear();
            batch.push(p);
        }
    }
    if batch.len()>1{Polyline(d,batch.as_ptr(),batch.len() as i32);}
    let (a,b)=project(last_x,last_y);
    fill(d,a-3,b-3,7,7,TEAL);
    SelectObject(d,prev);DeleteObject(pen);
    if std::env::args().any(|arg|arg=="--ui-test"||arg=="--selftest"){
        assert_eq!(GetPixel(d,a,b),TEAL);
    }
    BitBlt(dc,0,0,w,h,d,0,0,SRCCOPY);
    SelectObject(d,old);DeleteObject(bitmap);DeleteDC(d);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(mode:usize)->History {
        let mut h=History::default();
        h.reset(&Config{mode,port:0,mass:100.,ms:500,zero:1.,offset:5.,sample:String::new(),reactor:String::new()});
        h
    }
    fn point(h:&mut History,ms:i64,t:f64,p:f64){
        let mut s=demo(0.);
        s.at=chrono::DateTime::from_timestamp_millis(ms).unwrap().with_timezone(&chrono::Local);
        s.v=[25.,t,p,p];
        h.push(&s);
    }
    #[test]
    fn tpd_heating_baseline_peak_and_cutoff(){
        let mut h=run(1);
        for (i,(t,p)) in [(151.,1.),(200.,3.),(220.,2.),(220.,4.),(170.,9.)].into_iter().enumerate(){
            point(&mut h,i as i64,t,p);
        }
        let a=h.snapshot(1,1).unwrap();
        assert_eq!(a.points.last().unwrap().0,205.);
        let b=h.snapshot(1,4).unwrap();
        assert_eq!(&b.points[..3],&[(150.,0.),(156.,0.),(156.,0.)]);
        assert_eq!(b.points.len(),5);
        assert_eq!(b.points[4],(225.,b.points[3].1));
        assert!(b.points[4].1>0.);
    }
    #[test]
    fn desorption_resets_time_at_last_zero(){
        let mut h=run(2);
        for (ms,p) in [(0,0.),(500,1.),(60500,2.),(61000,1.)]{point(&mut h,ms,20.,p)}
        let c=h.snapshot(2,61000).unwrap();
        assert_eq!(c.points[0],(0.,0.));
        assert_eq!(c.points[1].0,1.);
        assert!((c.points[1].1-20000.*960.9/(8.314*298.15*100.)).abs()<1e-10);
        assert_eq!(c.points[2].1,0.);
    }
    #[test]
    fn absorption_full_history_immutable(){
        let mut h=run(3);
        for i in 0..5000{point(&mut h,i*500,20.,if i<2{2.}else{0.})}
        let c=h.snapshot(3,2000000).unwrap();
        assert_eq!(c.points.len(),4001);
        assert_eq!(c.points[0],(0.,0.));
        assert!((c.points[2].1-20000.*88.2/(8.314*298.15*100.)).abs()<1e-10);
        assert_eq!(h.snapshot(3,i64::MAX).unwrap().points.len(),5000);
        assert_eq!(c.points.len(),4001);
    }
    #[test]
    fn rejects_empty_mismatched_and_record_only(){
        let mut h=run(0);
        point(&mut h,0,20.,1.);
        assert!(h.snapshot(0,10).is_err());
        let mut h=run(2);
        assert!(h.snapshot(2,0).is_err());
        point(&mut h,1,30.,1.);
        assert!(h.snapshot(3,10).is_err());
        assert!(h.snapshot(2,0).is_err());
    }
}
