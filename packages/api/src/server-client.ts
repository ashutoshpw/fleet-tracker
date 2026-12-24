import type { Config } from './config/index';
import { ApiException, UnavailableException } from './errors';
import { isDouble } from './json/attributes';
import { readEntity } from './json/reader';
import { parseJson } from './json/parser';
import { writeValue } from './json/writer';
import {
  Attribute, Command, type DeviceAccumulators, type Event, Event as EventModel, QueuedCommand, writeEntity,
} from './model/index';

export interface ProtocolInfo {
  name: string;
  port: number;
  dataCommands: string[];
  textCommands: string[];
}

export interface ServerStatistics {
  [counter: string]: unknown;
}

const NOT_CONFIGURED = 'Fleet server is not configured (FLEET_SERVER_URL)';

/** Calls to the Rust server, see "Between the API and the Rust server" in architecture.md. */
export class ServerClient {
  constructor(
    private readonly url: string | null,
    private readonly secret: string | null,
    private readonly timeoutMillis = 15_000,
  ) {}

  static fromConfig(config: Config): ServerClient {
    return new ServerClient(
      config.env('FLEET_SERVER_URL')?.replace(/\/+$/, '') ?? null, config.env('FLEET_INTERNAL_SECRET') ?? null);
  }

  get configured(): boolean {
    return this.url !== null;
  }

  private async request(
    method: string, path: string, body?: { content: string | Uint8Array<ArrayBuffer>; type: string },
  ): Promise<string> {
    if (this.url === null) {
      throw new UnavailableException(NOT_CONFIGURED);
    }
    let response: Response;
    let text: string;
    try {
      response = await fetch(`${this.url}${path}`, {
        method,
        headers: {
          ...(this.secret ? { Authorization: `Bearer ${this.secret}` } : {}),
          ...(body ? { 'Content-Type': body.type } : {}),
        },
        body: body?.content,
        signal: AbortSignal.timeout(this.timeoutMillis),
      });
      text = await response.text();
    } catch {
      throw new UnavailableException('Fleet server is not reachable');
    }
    if (response.ok) return text;

    let message = `HTTP ${response.status}`;
    try {
      message = String((JSON.parse(text) as { error?: unknown }).error ?? message);
    } catch {
      // Not the server's own error format, for example a page from the tunnel.
      if (response.status >= 500) throw new UnavailableException('Fleet server is not reachable');
    }
    if (response.status === 401 || response.status === 403) {
      throw new UnavailableException('Fleet server refused FLEET_INTERNAL_SECRET');
    }
    throw new ApiException('java.lang.RuntimeException', message);
  }

  private json(method: string, path: string, content?: string): Promise<string> {
    return this.request(method, path, content === undefined ? undefined : { content, type: 'application/json' });
  }

  async health(): Promise<void> {
    await this.json('GET', '/internal/health');
  }

  /** Sends a command to a device. Returns the stored command when the device is not connected. */
  async sendCommand(command: Command): Promise<QueuedCommand | null> {
    const result = parseJson(await this.json('POST', '/internal/commands/send', writeEntity(Command, command))) as {
      queued?: boolean; command?: unknown;
    };
    return result.queued && result.command ? readEntity(QueuedCommand, writeValue(result.command)) : null;
  }

  async commandTypes(deviceId: number, textChannel: boolean): Promise<string[]> {
    const text = await this.json('GET', `/internal/commands/types?deviceId=${deviceId}&textChannel=${textChannel}`);
    return (JSON.parse(text) as { type: string }[]).map(({ type }) => type);
  }

  async protocols(): Promise<ProtocolInfo[]> {
    return JSON.parse(await this.json('GET', '/internal/protocols')) as ProtocolInfo[];
  }

  /** Runs a computed attribute on the latest position of a device. Returns the result as JSON, or null for none. */
  async testAttribute(deviceId: number, attribute: Attribute): Promise<string | null> {
    const text = await this.json(
      'POST', `/internal/attributes/test?deviceId=${deviceId}`, writeEntity(Attribute, attribute));
    const answer = parseJson(text) as { result?: unknown };
    return answer.result == null ? null : writeValue(answer.result, isDouble(answer, 'result'));
  }

  async geocode(latitude: number, longitude: number): Promise<string | null> {
    const text = await this.json('GET', `/internal/geocode?latitude=${latitude}&longitude=${longitude}`);
    return (JSON.parse(text) as { address?: string | null }).address ?? null;
  }

  async setAccumulators(values: DeviceAccumulators): Promise<void> {
    await this.json('POST', `/internal/devices/${values.deviceId}/accumulators`, JSON.stringify(values));
  }

  async putMedia(uniqueId: string, file: string, content: Uint8Array<ArrayBuffer>, type: string): Promise<void> {
    await this.request(
      'PUT', `/internal/media/${encodeURIComponent(uniqueId)}/${encodeURIComponent(file)}`, { content, type });
  }

  /** A file or stream part from the server, or null when it does not exist. */
  private async getBytes(path: string): Promise<Response | null> {
    if (this.url === null) {
      throw new UnavailableException(NOT_CONFIGURED);
    }
    const response = await fetch(`${this.url}${path}`, {
      headers: this.secret ? { Authorization: `Bearer ${this.secret}` } : {},
      signal: AbortSignal.timeout(this.timeoutMillis),
    }).catch(() => {
      throw new UnavailableException('Fleet server is not reachable');
    });
    if (response.status === 404) return null;
    if (!response.ok) throw new UnavailableException('Fleet server could not send the file');
    return response;
  }

  /** A photo, sound or video of a device. */
  getMedia(uniqueId: string, file: string): Promise<Response | null> {
    return this.getBytes(`/internal/media/${encodeURIComponent(uniqueId)}/${encodeURIComponent(file)}`);
  }

  /** Playlist or segment of live video: `live.m3u8` or `12.ts`. */
  getStream(deviceId: number, channel: number, file: string): Promise<Response | null> {
    return this.getBytes(`/internal/stream/${deviceId}/${channel}/${file}`);
  }

  /** Shows an event in the open browsers of some users. */
  async pushEvent(userIds: readonly number[], event: Event): Promise<void> {
    await this.json('POST', '/internal/socket/events',
      `{"userIds":${JSON.stringify(userIds)},"event":${writeEntity(EventModel, event)}}`);
  }

  async disconnectUser(userId: number): Promise<void> {
    await this.json('POST', `/internal/users/${userId}/disconnect`);
  }

  async statistics(): Promise<ServerStatistics> {
    return JSON.parse(await this.json('GET', '/internal/statistics')) as ServerStatistics;
  }
}
