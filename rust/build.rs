fn main() {
    println!("cargo:rerun-if-changed=../Assets/Maccy.ico");
    println!("cargo:rerun-if-changed=../Maccy/app.manifest");
    let manifest = include_str!("../Maccy/app.manifest").replace(
        "</assembly>",
        r#"
    <dependency><dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0"
      processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly></dependency></assembly>"#,
    );
    winresource::WindowsResource::new()
        .set_icon("../Assets/Maccy.ico")
        .set_manifest(&manifest)
        .set("ProductName", "Maccy for Windows")
        .set("FileDescription", "Maccy for Windows")
        .compile()
        .expect("Windows SDK resource compiler");
}
