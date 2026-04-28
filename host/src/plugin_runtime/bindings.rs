use wasmtime::component::bindgen;

bindgen!({
    path: "../plugin-sdk/wit/v1",
    world: "ledscape-plugin",
});
