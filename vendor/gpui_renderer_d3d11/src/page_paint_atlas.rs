use super::*;
use gpui::PlatformPagePaintTexture;
use std::{
    rc::Rc,
    sync::{
        Arc, Weak,
        atomic::{AtomicU64, Ordering},
    },
};

struct PagePaintTile {
    atlas: Weak<DirectXAtlas>,
    key: AtlasKey,
    tile: AtlasTile,
}

impl PlatformPagePaintTexture for PagePaintTile {
    fn tile(&self) -> Option<AtlasTile> {
        let atlas = self.atlas.upgrade()?;
        let valid = atlas.state.lock().contains(&self.key);
        valid.then_some(self.tile)
    }

    fn discard(&self) {
        if let Some(atlas) = self.atlas.upgrade() {
            let mut atlas = atlas.state.lock();
            // A page snapshot is transient. If its atlas page is now empty,
            // release it rather than keeping it as a spare for chart uploads.
            let recycle = std::mem::replace(&mut atlas.backend.recycle_pages, false);
            atlas.remove(&self.key);
            atlas.backend.recycle_pages = recycle;
        }
    }
}

impl Drop for PagePaintTile {
    fn drop(&mut self) {
        self.discard();
    }
}

impl DirectXAtlas {
    /// Publish the finished render target itself, after drawing has released
    /// the atlas lock and unbound the target from the output merger.
    pub(crate) fn store_page_paint(
        self: &Arc<Self>,
        target: ID3D11Texture2D,
        region: Bounds<DevicePixels>,
    ) -> anyhow::Result<Rc<dyn PlatformPagePaintTexture>> {
        static NEXT_PAGE: AtomicU64 = AtomicU64::new(1);
        let key = AtlasKey::PagePaint(NEXT_PAGE.fetch_add(1, Ordering::Relaxed));
        let extent = Size {
            width: region.right(),
            height: region.bottom(),
        };
        let tile = self
            .state
            .lock()
            .get_or_insert_tile(key.clone(), |backend, kind| {
                // Reserve the whole texture so no other tile can pin it after the
                // transition. The sprite samples only the page in window coordinates.
                let Some(mut tile) = backend.publish_page(kind, target, extent, extent, true)
                else {
                    return Ok(None);
                };
                tile.bounds = region;
                backend.fresh.insert((tile.texture_id, tile.tile_id.0));
                Ok(Some(tile))
            })?
            .ok_or_else(|| anyhow::anyhow!("page atlas allocation failed"))?;
        Ok(Rc::new(PagePaintTile {
            atlas: Arc::downgrade(self),
            key,
            tile,
        }))
    }
}
