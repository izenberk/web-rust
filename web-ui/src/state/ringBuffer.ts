/**
 * Fixed-capacity O(1) circular buffer that overwrites the oldest slot when full.
 * Guarantees strictly bounded browser memory and zero O(N) copy churn across long sessions.
 */
export class RingBuffer<T> {
  readonly capacity: number;
  private readonly slots: (T | undefined)[];
  private head = 0;
  private count = 0;
  private rev = 0;

  constructor(capacity: number) {
    if (!Number.isInteger(capacity) || capacity <= 0) {
      throw new RangeError("RingBuffer capacity must be a positive integer");
    }
    this.capacity = capacity;
    this.slots = new Array<T | undefined>(capacity);
  }

  get length(): number {
    return this.count;
  }

  get revision(): number {
    return this.rev;
  }

  push(item: T): void {
    const writeIdx = (this.head + this.count) % this.capacity;
    this.slots[writeIdx] = item;
    if (this.count < this.capacity) {
      this.count += 1;
    } else {
      this.head = (this.head + 1) % this.capacity;
    }
    this.rev += 1;
  }

  clear(): void {
    this.slots.fill(undefined);
    this.head = 0;
    this.count = 0;
    this.rev += 1;
  }

  latest(): T | undefined {
    if (this.count === 0) {
      return undefined;
    }
    const idx = (this.head + this.count - 1) % this.capacity;
    return this.slots[idx];
  }

  /**
   * Returns elements ordered oldest -> newest.
   */
  toArray(): T[] {
    const out: T[] = new Array<T>(this.count);
    for (let i = 0; i < this.count; i += 1) {
      const idx = (this.head + i) % this.capacity;
      out[i] = this.slots[idx] as T;
    }
    return out;
  }
}
