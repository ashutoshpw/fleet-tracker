export type DataType =
  | 'altitude'
  | 'color'
  | 'distance'
  | 'energy'
  | 'hours'
  | 'percentage'
  | 'speed'
  | 'voltage'
  | 'volume';

export type AttributeType = 'string' | 'number' | 'boolean';

export interface AttributeDefinition {
  name: string;
  /** Missing for values that are neither text, number nor boolean, such as a list of IDs. */
  type?: AttributeType;
  dataType?: DataType;
  /** A field of the object itself and not a key in `attributes`. */
  property?: boolean;
}

export type AttributeDefinitions = Record<string, AttributeDefinition>;

export interface CommandAttribute {
  key: string;
  name: string;
  type: AttributeType;
}
