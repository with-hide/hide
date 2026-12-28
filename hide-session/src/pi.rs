//! Pi's sessions and omp's, which keep Pi's shape: one JSONL file each, in a
//! folder named after the checkout, its first line the session's own header.

use crate::store::Store;

pub(crate) static PI: Store = Store {
    below_home: None,
    checked_path: crate::native_file::checked_below,
};

pub(crate) static OMP: Store = Store {
    below_home: None,
    checked_path: crate::native_file::checked_below,
};
