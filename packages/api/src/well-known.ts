// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2025 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript.
import { Config } from './config/index';

/**
 * Answers /.well-known/ requests about the OpenID provider. These addresses are outside /api, so the
 * host of the app has to route them here. Null for a path that is not known.
 */
export function wellKnown(path: string, config: Config = new Config()): Response | null {
  const issuer = `${config.webUrl}/api/oidc`;
  const common = {
    response_types_supported: ['code'],
    grant_types_supported: ['authorization_code'],
    scopes_supported: ['openid', 'profile', 'email'],
  };
  const methods = {
    code_challenge_methods_supported: ['S256', 'plain'],
    token_endpoint_auth_methods_supported: ['client_secret_basic', 'client_secret_post', 'none'],
  };
  switch (path.replace(/^\/?(\.well-known\/)?/, '')) {
    case 'openid-configuration':
    case 'openid-configuration/api/oidc':
      return Response.json({
        issuer,
        authorization_endpoint: `${issuer}/authorize`,
        token_endpoint: `${issuer}/token`,
        userinfo_endpoint: `${issuer}/userinfo`,
        jwks_uri: `${issuer}/jwks`,
        subject_types_supported: ['public'],
        ...common,
        id_token_signing_alg_values_supported: ['ES256'],
        ...methods,
      });
    case 'oauth-authorization-server':
    case 'oauth-authorization-server/api/oidc':
      return Response.json({
        issuer,
        authorization_endpoint: `${issuer}/authorize`,
        token_endpoint: `${issuer}/token`,
        jwks_uri: `${issuer}/jwks`,
        ...common,
        ...methods,
      });
    case 'oauth-protected-resource':
    case 'oauth-protected-resource/api/mcp':
      return Response.json({
        issuer,
        authorization_servers: [issuer],
        jwks_uri: `${issuer}/jwks`,
        scopes_supported: common.scopes_supported,
        resource: `${config.webUrl}/api/mcp`,
      });
    default:
      return null;
  }
}
