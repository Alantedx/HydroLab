fn main(){
    use std::{env,path::PathBuf,process::Command};
    let out=PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("app.res");
    println!("cargo:rerun-if-changed=hydro.ico");
    println!("cargo:rerun-if-changed=app.rc");
    let rc=env::var_os("RC").unwrap_or_else(||"rc.exe".into());
    let status=Command::new(rc).args(["/nologo","/fo"]).arg(&out).arg("app.rc").status().expect("Set RC to the Windows SDK rc.exe path");
    assert!(status.success());
    println!("cargo:rustc-link-arg-bin=HydroLab={}",out.display());
}
