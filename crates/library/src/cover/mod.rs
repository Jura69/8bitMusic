// SPDX-License-Identifier: GPL-3.0-or-later

//! Cover art pipeline: picture selection, image processing, sidecar resolution and the
//! on-disk cover cache. May use `store`.

pub mod cover_cache_store;
pub mod cover_image_processing;
pub mod cover_picture_select;
pub mod cover_source_resolver;
