//! A made-up protocol for what OsmAnd doesn't show: open connections, commands, UDP and mistakes.

use fleet_core::prelude::*;

/// Lines of `id,lat,lon`, answered with `ok`. `id` alone only signs in, and `panic` makes the decoder panic.
pub fn protocol() -> Protocol {
    Protocol::new("demo")
        .data_commands(&[Command::TYPE_CUSTOM, Command::TYPE_ENGINE_STOP])
        .tcp(|pipeline, _config| {
            pipeline.frame(LineBasedFrameDecoder::new(1024));
            pipeline.string_encoder().string_decoder().encoder(Demo).decoder(Demo);
        })
        .udp(|pipeline, _config| {
            pipeline.string_encoder().string_decoder().encoder(Demo).decoder(Demo);
        })
}

/// Fetches its positions from a server, as some protocols do.
pub fn polling_protocol() -> Protocol {
    Protocol::new("demopoll").client(|pipeline, _config| {
        pipeline.frame(LineBasedFrameDecoder::new(1024));
        pipeline.string_encoder().string_decoder().decoder(Demo).poller(Ask);
    })
}

struct Ask;

impl Poller for Ask {
    fn interval(&self) -> i64 {
        1
    }

    fn send_request(&mut self, ctx: &mut Context) -> Result<()> {
        ctx.write("more\n");
        Ok(())
    }
}

struct Demo;

impl ProtocolDecoder for Demo {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let text = message.into_text()?;
        assert!(text != "panic", "asked to panic");
        let parts: Vec<&str> = text.trim().split(',').collect();
        let Some(session) = ctx.device_session(&parts[..1])? else { return Ok(None) };
        ctx.write("ok\n");
        let [_, latitude, longitude] = parts[..] else { return Ok(None) };
        let mut position = ctx.new_position(&session);
        position.set_time(Date::now());
        position.set_valid(true);
        position.set_latitude(latitude.parse()?)?;
        position.set_longitude(longitude.parse()?)?;
        Ok(Some(vec![position]))
    }
}

impl ProtocolEncoder for Demo {
    fn encode(&mut self, _ctx: &mut Context, command: &mut Command) -> Result<Option<Message>> {
        Ok(Some(match command.kind.as_str() {
            Command::TYPE_ENGINE_STOP => "stop\n".into(),
            _ => format!("{}\n", command.text(Command::KEY_DATA)).into(),
        }))
    }
}
