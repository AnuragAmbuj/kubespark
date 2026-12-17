fn main() {
    #[cfg(windows)]
    {
        let mut resource = winres::WindowsResource::new();
        resource.set_icon("assets/app-icon/kubespark.ico");
        resource.set("ProductName", "KubeSpark");
        resource.set("FileDescription", "KubeSpark Kubernetes Client");
        resource.set("LegalCopyright", "MIT");
        resource
            .compile()
            .expect("failed to compile Windows resources");
    }
}
