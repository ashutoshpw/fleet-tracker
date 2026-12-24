// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2017 - 2026 Anton Tananaev (anton@traccar.org),
// Copyright 2017 Andrey Kunitsyn (andrey@traccar.org), Apache License 2.0. Modified: rewritten in Rust.

//! Commands to devices: over the open connection, by text message, by push message, or from the queue later.

mod senders;

pub use senders::{AccessToken, PushUrls};

use std::collections::BTreeSet;
use std::sync::Arc;

use anyhow::{Context as _, Result, anyhow, bail};
use fleet_core::context::Context;
use fleet_core::model::{Command, Position};
use fleet_core::pipeline::Protocol;
use fleet_processing::directory::Directory as _;
use fleet_processing::model::{Device, QueuedCommand};

use crate::app::Core;
use crate::db;
use crate::services::DecoderServices;
use senders::Sender;

/// Every command type of Traccar, in the order of its source.
pub const TYPES: &[&str] = &[
    Command::TYPE_CUSTOM,
    Command::TYPE_IDENTIFICATION,
    Command::TYPE_POSITION_SINGLE,
    Command::TYPE_POSITION_PERIODIC,
    Command::TYPE_POSITION_STOP,
    Command::TYPE_ENGINE_STOP,
    Command::TYPE_ENGINE_RESUME,
    Command::TYPE_ALARM_ARM,
    Command::TYPE_ALARM_DISARM,
    Command::TYPE_ALARM_DISMISS,
    Command::TYPE_SET_TIMEZONE,
    Command::TYPE_REQUEST_PHOTO,
    Command::TYPE_POWER_OFF,
    Command::TYPE_REBOOT_DEVICE,
    Command::TYPE_FACTORY_RESET,
    Command::TYPE_SEND_SMS,
    Command::TYPE_SEND_USSD,
    Command::TYPE_SOS_NUMBER,
    Command::TYPE_SILENCE_TIME,
    Command::TYPE_SET_PHONEBOOK,
    Command::TYPE_MESSAGE,
    Command::TYPE_VOICE_MESSAGE,
    Command::TYPE_OUTPUT_CONTROL,
    Command::TYPE_VOICE_MONITORING,
    Command::TYPE_SET_AGPS,
    Command::TYPE_SET_INDICATOR,
    Command::TYPE_CONFIGURATION,
    Command::TYPE_GET_VERSION,
    Command::TYPE_FIRMWARE_UPDATE,
    Command::TYPE_SET_CONNECTION,
    Command::TYPE_SET_ODOMETER,
    Command::TYPE_GET_MODEM_STATUS,
    Command::TYPE_GET_DEVICE_STATUS,
    Command::TYPE_SET_SPEED_LIMIT,
    Command::TYPE_MODE_POWER_SAVING,
    Command::TYPE_MODE_DEEP_SLEEP,
    Command::TYPE_VIDEO_START,
    Command::TYPE_VIDEO_STOP,
    Command::TYPE_ALARM_GEOFENCE,
    Command::TYPE_ALARM_BATTERY,
    Command::TYPE_ALARM_SOS,
    Command::TYPE_ALARM_REMOVE,
    Command::TYPE_ALARM_CLOCK,
    Command::TYPE_ALARM_SPEED,
    Command::TYPE_ALARM_FALL,
    Command::TYPE_ALARM_VIBRATION,
];

/// Commands of a protocol for one channel. Every protocol takes custom ones.
pub fn supported(protocol: &Protocol, text_channel: bool) -> BTreeSet<&'static str> {
    let commands = if text_channel { &protocol.text_commands } else { &protocol.data_commands };
    commands.iter().copied().chain([Command::TYPE_CUSTOM]).collect()
}

impl Core {
    async fn latest_position(&self, device_id: i64) -> Result<Option<Arc<Position>>> {
        self.cache.load_history(device_id).await?;
        Ok(self.cache.last_position(device_id))
    }

    fn position_protocol(&self, position: Option<&Position>) -> Option<&Arc<Protocol>> {
        self.protocols.get(position?.protocol.as_deref()?)
    }

    /// Java `CommandsManager.sendCommand`. Returns the stored command when the device can't get it now.
    pub async fn send_command(self: &Arc<Self>, mut command: Command) -> Result<Option<QueuedCommand>> {
        let device_id = command.device_id;
        let entry = self.cache.entry(device_id).with_context(|| format!("unknown device {device_id}"))?;
        let device = entry.device();
        if let Some(data) = command.get_string(Command::KEY_DATA).filter(|data| data.contains("{uniqueId}")) {
            command.set(Command::KEY_DATA, data.replace("{uniqueId}", &device.unique_id));
        }
        if command.text_channel {
            self.send_text_command(entry.tenant, &device, command).await?;
            return Ok(None);
        }
        if let Some(sender) = Sender::of(self, &device) {
            sender.send(self, &device, &command).await?;
            return Ok(None);
        }
        if let Some(session) = self.sessions.device(device_id).filter(|session| session.supports_live_commands()) {
            session.send(command).await.map_err(|error| anyhow!(error))?;
            return Ok(None);
        }
        if command.get_bool(Command::KEY_NO_QUEUE) {
            bail!("Failed to send command");
        }
        let mut queued = QueuedCommand::from(&command);
        queued.id = db::queue_command(&self.pool, entry.tenant, &queued).await?;
        self.cache.mark_queued_commands(device_id, true);
        Ok(Some(queued))
    }

    async fn send_text_command(self: &Arc<Self>, tenant: i64, device: &Device, mut command: Command) -> Result<()> {
        let sms = self.sms.as_ref().context("SMS not configured")?;
        let position = self.latest_position(device.id).await?;
        let text = if position.is_some() {
            let protocol = self.position_protocol(position.as_deref()).context("unknown protocol")?;
            let mut context = Context::new(protocol.name, Arc::new(DecoderServices(self.clone())), None);
            protocol.encode_text_command(&mut context, &mut command)?
        } else if command.kind == Command::TYPE_CUSTOM {
            command.get_string(Command::KEY_DATA).context("command has no data")?
        } else {
            bail!("Command {} is not supported", command.kind);
        };
        let phone = device.phone.as_deref().filter(|phone| !phone.is_empty()).context("Device has no phone number")?;
        self.statistics.sms_sent(tenant);
        sms.send(phone, &text).await
    }

    /// Sends one of the commands that users save, for a notification.
    pub async fn send_saved_command(self: &Arc<Self>, tenant: i64, command_id: i64, device_id: i64) -> Result<()> {
        let mut command =
            db::read_command(&self.pool, tenant, command_id).await?.context("Saved command not provided")?;
        command.device_id = device_id;
        self.send_command(command).await?;
        Ok(())
    }

    /// Sends waiting commands to a device that is connected. Java `CommandsManager.updateCommand`.
    pub async fn send_queued_commands(self: &Arc<Self>, device_id: i64) {
        let Some(session) = self.sessions.device(device_id).filter(|session| session.supports_live_commands()) else {
            return;
        };
        match self.take_commands(device_id, usize::MAX).await {
            Ok(commands) => {
                for command in commands {
                    if let Err(error) = session.send(command).await {
                        tracing::warn!(device_id, error, "cannot send a queued command");
                    }
                }
            }
            Err(error) => tracing::warn!(device_id, "cannot read queued commands: {error:#}"),
        }
    }

    /// Types that a device understands, by the protocol of its latest position.
    pub async fn command_types(&self, device_id: i64, text_channel: bool) -> Result<Vec<&'static str>> {
        let entry = self.cache.entry(device_id).with_context(|| format!("unknown device {device_id}"))?;
        if let Some(sender) = Sender::of(self, &entry.device()) {
            return Ok(sender.supported_commands().to_vec());
        }
        let position = self.latest_position(device_id).await?;
        Ok(match self.position_protocol(position.as_deref()) {
            Some(protocol) => supported(protocol, text_channel).into_iter().collect(),
            None => vec![Command::TYPE_CUSTOM],
        })
    }
}
