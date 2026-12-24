import { createHash, createHmac } from 'node:crypto';

export interface AwsRequest {
  url: string;
  headers: Record<string, string>;
  body: string;
  region: string;
  service: string;
  accessKey: string;
  secretKey: string;
  date: Date;
}

const sha256 = (text: string) => createHash('sha256').update(text).digest('hex');
const hmac = (key: string | Buffer, text: string) => createHmac('sha256', key).update(text).digest();

/** Headers of a POST request with an AWS Signature, version 4. */
export function signAws(request: AwsRequest): Record<string, string> {
  const { pathname, host } = new URL(request.url);
  const time = request.date.toISOString().replace(/[-:]|\.\d{3}/g, '');
  const day = time.slice(0, 8);
  const headers = { ...request.headers, 'X-Amz-Date': time };

  const signed = Object.entries({ ...headers, Host: host })
    .map(([name, value]) => [name.toLowerCase(), value.trim()] as const).sort(([a], [b]) => (a < b ? -1 : 1));
  const names = signed.map(([name]) => name).join(';');
  const canonical = ['POST', pathname, '', ...signed.map(([name, value]) => `${name}:${value}`), '', names, sha256(request.body)];
  const scope = `${day}/${request.region}/${request.service}/aws4_request`;
  const text = ['AWS4-HMAC-SHA256', time, scope, sha256(canonical.join('\n'))].join('\n');
  const key = [day, request.region, request.service, 'aws4_request']
    .reduce<string | Buffer>(hmac, `AWS4${request.secretKey}`);
  const signature = createHmac('sha256', key).update(text).digest('hex');
  return {
    ...headers,
    Authorization: `AWS4-HMAC-SHA256 Credential=${request.accessKey}/${scope}, SignedHeaders=${names}, Signature=${signature}`,
  };
}
