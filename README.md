# control4-soap

The **c4soap** wire protocol: a Control4 Director's own protocol, one
NUL-terminated XML document per message over cert-pinned mutual TLS on port
5021. This crate is the client side of it, used by
[openComposer](https://github.com/The1TrueJoe/openComposer) and the Control4
navigator tools.

```rust,no_run
use std::time::Duration;
use control4_soap::soap::{Call, Connection, Identity, TLS_PORT};

async fn demo(identity: &Identity) -> Result<(), Box<dyn std::error::Error>> {
    let conn = Connection::connect("192.168.1.172", TLS_PORT, identity, None).await?;
    let items = conn.call(Call::new("GetItems").timeout(Duration::from_secs(180))).await?;
    println!("{}", items.body());
    Ok(())
}
```

## What's here

- `soap`: `Connection`, the typed `Call` builder, `Value`, `Reply`, `Event`,
  `Identity`, and the TLS/pinning setup (`tls_config`, `split_addr`). `Call`
  reproduces Composer's exact wire bytes and is test-locked; it is not a
  generic XML serializer.
- `devicecommand`: the `<devicecommand>` payload of `SendToDevice` and of
  programming lines. `DeviceCommand` builds it byte-exact and reads it back;
  `is_read_command` and `reply_failure` are the conventions around it.

  ```rust
  use control4_soap::{devicecommand::DeviceCommand, soap::Call};

  let data = DeviceCommand::new("SET_LEVEL").param("LEVEL", "INTEGER", "75");
  let call = Call::new("SendToDevice").num("iddevice", 30).xml("data", data);
  ```
- `xml`: small `roxmltree` read helpers used by the protocol.

Composer issues RSA client keys shorter than 2048 bits, which `ring` refuses;
the TLS layer falls back to RustCrypto's `rsa` to sign with them.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option.
