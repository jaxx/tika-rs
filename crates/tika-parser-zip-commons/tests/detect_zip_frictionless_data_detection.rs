// SPDX-License-Identifier: Apache-2.0

//! Port of `FrictionlessDataDetectionTest`.

mod common;

use common::*;

// Java: FrictionlessDataDetectionTest#testWACZDetection
#[test]
fn test_wacz_detection() {
    let metadata_list = get_recursive_metadata("testWACZ.wacz");
    assert_eq!(Some("application/x-wacz"), content_type(&metadata_list[0]));
}
