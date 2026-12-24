const REASONS: Record<number, string> = {
  400: 'Bad Request',
  401: 'Unauthorized',
  403: 'Forbidden',
  404: 'Not Found',
  405: 'Method Not Allowed',
  406: 'Not Acceptable',
  409: 'Conflict',
  413: 'Request Entity Too Large',
  415: 'Unsupported Media Type',
  429: 'Too Many Requests',
  500: 'Internal Server Error',
  501: 'Not Implemented',
  502: 'Bad Gateway',
  503: 'Service Unavailable',
};

/**
 * An error whose text reaches the client. Traccar answers with the Java exception, class name
 * included, and clients show its first line, so the class name is part of the contract.
 */
export class ApiException extends Error {
  constructor(
    readonly javaClass: string,
    message: string,
    readonly status = 400,
    options?: ErrorOptions,
  ) {
    super(message, options);
    this.name = javaClass;
  }
}

/** Refused by permissions, or a failed sign-in. */
export class SecurityException extends ApiException {
  constructor(message: string) {
    super('java.lang.SecurityException', message);
  }
}

/** Someone else may have registered the email of the person who signs in through an identity provider. */
export class UnverifiedEmailException extends SecurityException {
  constructor() {
    super('This email has a password account. Reset its password first.');
  }
}

/** The password was right, but not the one-time code. */
export class WrongCodeException extends SecurityException {
  constructor() {
    super('User authorization failed');
  }
}

/** The password was right and the account also needs a one-time code. */
export class CodeRequiredException extends SecurityException {
  constructor() {
    super('Code not provided');
  }
}

export class IllegalArgumentException extends ApiException {
  constructor(message: string) {
    super('java.lang.IllegalArgumentException', message);
  }
}

export class RuntimeException extends ApiException {
  constructor(message: string) {
    super('java.lang.RuntimeException', message);
  }
}

export class NumberFormatException extends ApiException {
  constructor(value: string) {
    super('java.lang.NumberFormatException', `For input string: "${value}"`);
  }
}

/** Traccar fails with a null pointer where an object is missing; clients see its message. */
export class NullPointerException extends ApiException {
  /** `source` is the name of a variable, or the method whose result was null when `returned` is set. */
  constructor(call: string, source: string, returned = false) {
    super('java.lang.NullPointerException',
      `Cannot invoke "${call}" because ${returned ? 'the return value of ' : ''}"${source}" is null`);
  }
}

export class StorageException extends ApiException {
  constructor(message: string, options?: ErrorOptions) {
    super('org.traccar.storage.StorageException', message, 400, options);
  }
}

/**
 * Answers with an HTTP status. Unlike other errors it is a planned outcome, so the request's
 * transaction is still committed.
 */
export class HttpException extends ApiException {
  constructor(
    status: number,
    readonly headers: Record<string, string> = {},
    javaClass = 'jakarta.ws.rs.WebApplicationException',
    message = `HTTP ${status} ${REASONS[status] ?? ''}`.trimEnd(),
  ) {
    super(javaClass, message, status);
  }
}

/** An exception that Traccar throws without a text, so that clients see only its class. */
export class SilentException extends ApiException {
  constructor(javaClass: string) {
    super(javaClass, '');
  }
}

/** The request body does not fit the model. Answered as plain text without a class name, like Jackson does. */
export class BodyException extends Error {}

/** A part of Fleet that this request needs is not set up or not reachable. */
export class UnavailableException extends HttpException {
  constructor(message: string) {
    super(503, {}, 'java.lang.IllegalStateException', message);
  }
}
