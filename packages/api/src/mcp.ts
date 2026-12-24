// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2025 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript, without sessions.
import { errorText } from './logger';
import tools from './mcp-tools.json';

/**
 * Traccar's MCP server at /api/mcp, which lets AI assistants read devices, positions and reports. Each tool is a GET
 * request of the API with the caller's own token. `mcp-tools.json` holds the operations that Traccar's openapi.yaml marks
 * with `x-mcp`. Every request stands alone, so any instance can answer it.
 */
export interface McpBackend {
  /** Whether a bearer token belongs to a user who may sign in. */
  authenticate(authorization: string): Promise<boolean>;
  /** Sends a GET request to the API. */
  get(path: string, authorization: string): Promise<Response>;
}

type Id = string | number | null;

interface Message {
  jsonrpc?: unknown;
  id?: Id;
  method?: unknown;
  params?: Record<string, unknown>;
}

class RpcError extends Error {
  constructor(readonly code: number, message: string) {
    super(message);
  }
}

const VERSIONS = ['2025-11-25', '2025-06-18', '2025-03-26', '2024-11-05'];

const ANNOTATIONS = {
  readOnlyHint: true, destructiveHint: false, idempotentHint: true, openWorldHint: false,
};

function unauthorized(description: string): Response {
  return Response.json({ error: 'unauthorized', error_description: description }, {
    status: 401, headers: { 'WWW-Authenticate': 'Bearer error="invalid_token"' },
  });
}

async function callTool(backend: McpBackend, authorization: string, params: Record<string, unknown>) {
  const tool = tools.find(({ name }) => name === params.name);
  if (!tool) throw new RpcError(-32602, `Unknown tool: ${String(params.name)}`);
  const query = new URLSearchParams();
  for (const [name, value] of Object.entries(params.arguments ?? {})) {
    for (const item of Array.isArray(value) ? value : [value]) {
      if (item !== null && item !== undefined) query.append(name, String(item));
    }
  }
  try {
    const response = await backend.get(query.size > 0 ? `${tool.path}?${query}` : tool.path, authorization);
    const body = await response.text();
    return response.ok
      ? { content: [{ type: 'text', text: body }], isError: false }
      : { content: [{ type: 'text', text: `Request failed with status ${response.status}: ${body}` }], isError: true };
  } catch (error) {
    return { content: [{ type: 'text', text: errorText(error) }], isError: true };
  }
}

async function answer(backend: McpBackend, authorization: string, { method, params = {} }: Message): Promise<unknown> {
  switch (method) {
    case 'initialize':
      return {
        protocolVersion: VERSIONS.find((version) => version === params.protocolVersion) ?? VERSIONS[0],
        capabilities: { prompts: { listChanged: false }, resources: { subscribe: false, listChanged: false }, tools: { listChanged: false } },
        serverInfo: { name: 'traccar-mcp', version: '1.0.0' },
      };
    case 'ping':
      return {};
    case 'tools/list':
      return {
        tools: tools.map(({ name, title, inputSchema }) => ({ name, title, inputSchema, annotations: ANNOTATIONS })),
      };
    case 'tools/call':
      return callTool(backend, authorization, params);
    case 'resources/list':
      return { resources: [] };
    case 'resources/templates/list':
      return { resourceTemplates: [] };
    case 'prompts/list':
      return { prompts: [] };
    default:
      throw new RpcError(-32601, `Method not found: ${String(method)}`);
  }
}

const failure = (id: Id, code: number, message: string) => ({ jsonrpc: '2.0', id, error: { code, message } });

export async function handleMcp(request: Request, backend: McpBackend): Promise<Response> {
  const authorization = request.headers.get('Authorization');
  if (!authorization?.trim()) return unauthorized('Missing Authorization header');
  if (!/^bearer \s*\S/i.test(authorization)) return unauthorized('Authorization header must be a Bearer token');
  if (!(await backend.authenticate(authorization))) return unauthorized('Invalid access token');

  // Without sessions there is no stream to open and nothing to end.
  if (request.method !== 'POST') return new Response(null, { status: 405, headers: { Allow: 'POST' } });

  let message: Message;
  try {
    message = await request.json() as Message;
  } catch {
    return Response.json(failure(null, -32700, 'Parse error'), { status: 400 });
  }
  if (typeof message !== 'object' || message === null || Array.isArray(message) || message.jsonrpc !== '2.0') {
    return Response.json(failure(null, -32600, 'Invalid request'), { status: 400 });
  }
  if (message.id === undefined || message.method === undefined) return new Response(null, { status: 202 });

  const id = message.id;
  try {
    return Response.json({ jsonrpc: '2.0', id, result: await answer(backend, authorization, message) });
  } catch (error) {
    if (!(error instanceof RpcError)) throw error;
    return Response.json(failure(id, error.code, error.message));
  }
}
