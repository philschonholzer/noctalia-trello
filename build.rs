fn main() {
    let config = slint_build::CompilerConfiguration::new()
        .with_style("fluent-dark".into())
        .with_bundled_translations("lang");
    slint_build::compile_with_config("ui/popup.slint", config).expect("failed to compile Slint UI");
}
