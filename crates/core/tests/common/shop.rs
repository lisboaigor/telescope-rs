//! A small TypeScript project for the tests, written when they run: this repository has no
//! TypeScript to read, and keeps no project that is not itself.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

const FILES: &[(&str, &str)] = &[
    (
        "package.json",
        r#"{ "name": "shop", "private": true }
"#,
    ),
    (
        "src/catalog/products/index.ts",
        r#"import type { Money } from '@/core/domain/money';

export interface Product {
  id: string;
  price: Money;
}
"#,
    ),
    (
        "src/checkout/cart/CartPage.tsx",
        r#"import { CartStore } from './cartStore';

export const CartPage = ({ store }: { store: CartStore }) => <p>{store.total().cents}</p>;
"#,
    ),
    (
        "src/checkout/cart/cartStore.ts",
        r#"import type { Product } from '@/catalog/products';
import { sum, type Money } from '../../core/domain/money';

export interface CartState {
  items: Product[];
}

export class CartStore implements CartState {
  items: Product[] = [];

  addItem(product: Product): void {
    this.items.push(product);
  }

  total(): Money {
    return sum(this.items.map((item) => item.price));
  }
}
"#,
    ),
    (
        "src/checkout/cart/index.ts",
        r#"export * from './cartStore';
"#,
    ),
    (
        "src/checkout/flow/submitOrder.ts",
        r#"export async function submitOrder(): Promise<number> {
  const { CartStore } = await import('../cart/cartStore');
  return new CartStore().total().cents;
}
"#,
    ),
    (
        "src/core/domain/money.ts",
        r#"export type Money = { cents: number };

export const sum = (values: Money[]): Money => ({
  cents: values.reduce((total, value) => total + value.cents, 0),
});
"#,
    ),
    (
        "tsconfig.json",
        r#"{ "compilerOptions": { "strict": true, "jsx": "react-jsx", "baseUrl": ".", "paths": { "@/*": ["src/*"] } } }
"#,
    ),
];

/// Writes the project in a folder of its own, called `shop-ts`, and returns it.
pub fn create() -> PathBuf {
    // The tests run at the same time.
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    let own = format!("shop-{}-{count}", env!("CARGO_CRATE_NAME"));
    let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(own)
        .join("shop-ts");
    if root.exists() {
        fs::remove_dir_all(&root).unwrap();
    }
    for (path, content) in FILES {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    root
}
