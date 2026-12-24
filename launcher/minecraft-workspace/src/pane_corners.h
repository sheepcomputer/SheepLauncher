#ifndef MW_PANE_CORNERS_H
#define MW_PANE_CORNERS_H

#import <AppKit/AppKit.h>
#import <QuartzCore/QuartzCore.h>
#import <objc/runtime.h>

static inline void mw_clip_pane_corners(NSView *view, CGFloat radius, BOOL roundTop) {
    CALayer *layer = view.layer;
    if (!layer) return;
    NSPoint bottom = NSMakePoint(NSMidX(view.bounds), view.isFlipped ? NSMaxY(view.bounds) : NSMinY(view.bounds));
    BOOL bottomIsMaxY = [view convertPointToLayer:bottom].y > CGRectGetMidY(layer.bounds);
    CACornerMask corners = bottomIsMaxY
        ? kCALayerMinXMaxYCorner | kCALayerMaxXMaxYCorner
        : kCALayerMinXMinYCorner | kCALayerMaxXMinYCorner;
    if (roundTop) {
        corners = kCALayerMinXMaxYCorner | kCALayerMaxXMaxYCorner |
            kCALayerMinXMinYCorner | kCALayerMaxXMinYCorner;
    }
    if (layer.cornerRadius == radius && layer.maskedCorners == corners && layer.masksToBounds) return;

    [CATransaction begin];
    [CATransaction setDisableActions:YES];
    layer.maskedCorners = corners;
    layer.cornerRadius = radius;
    layer.masksToBounds = YES;
    [CATransaction commit];
}

static inline void mw_mask_pane_cutouts(NSView *view, NSArray<NSValue *> *cutouts, CALayer *outline) {
    static char maskKey, cutoutsKey, outlineKey;
    CALayer *layer = view.layer;
    if (!layer) return;
    CAShapeLayer *mask = objc_getAssociatedObject(view, &maskKey);
    CALayer *previousOutline = objc_getAssociatedObject(view, &outlineKey);
    if (layer.mask && layer.mask != mask && layer.mask != previousOutline) return;
    if (outline != previousOutline) {
        objc_setAssociatedObject(view, &outlineKey, outline, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
    }
    if (!cutouts.count) {
        if (mask.mask) mask.mask = nil;
        if (layer.mask != outline) layer.mask = outline;
        return;
    }
    if (mask && layer.mask == mask && CGRectEqualToRect(mask.frame, layer.bounds) &&
        [cutouts isEqualToArray:objc_getAssociatedObject(view, &cutoutsKey)]) {
        if (mask.mask != outline) mask.mask = outline;
        return;
    }
    if (!mask) {
        mask = [CAShapeLayer layer];
        objc_setAssociatedObject(view, &maskKey, mask, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
    }
    objc_setAssociatedObject(view, &cutoutsKey, cutouts, OBJC_ASSOCIATION_COPY_NONATOMIC);

    NSMutableArray<NSValue *> *regions = [NSMutableArray arrayWithObject:[NSValue valueWithRect:layer.bounds]];
    for (NSValue *value in cutouts) {
        CGRect cutout = [view convertRectToLayer:value.rectValue];
        NSMutableArray<NSValue *> *remaining = [NSMutableArray array];
        for (NSValue *region in regions) {
            CGRect rect = region.rectValue;
            CGRect overlap = CGRectIntersection(rect, cutout);
            if (CGRectIsEmpty(overlap)) {
                [remaining addObject:region];
                continue;
            }
            CGRect strips[] = {
                CGRectMake(CGRectGetMinX(rect), CGRectGetMinY(rect), CGRectGetWidth(rect),
                    CGRectGetMinY(overlap) - CGRectGetMinY(rect)),
                CGRectMake(CGRectGetMinX(rect), CGRectGetMaxY(overlap), CGRectGetWidth(rect),
                    CGRectGetMaxY(rect) - CGRectGetMaxY(overlap)),
                CGRectMake(CGRectGetMinX(rect), CGRectGetMinY(overlap),
                    CGRectGetMinX(overlap) - CGRectGetMinX(rect), CGRectGetHeight(overlap)),
                CGRectMake(CGRectGetMaxX(overlap), CGRectGetMinY(overlap),
                    CGRectGetMaxX(rect) - CGRectGetMaxX(overlap), CGRectGetHeight(overlap)),
            };
            for (size_t i = 0; i < sizeof(strips) / sizeof(strips[0]); i++) {
                if (!CGRectIsEmpty(strips[i])) [remaining addObject:[NSValue valueWithRect:strips[i]]];
            }
        }
        regions = remaining;
    }
    CGMutablePathRef path = CGPathCreateMutable();
    for (NSValue *region in regions) CGPathAddRect(path, NULL, region.rectValue);
    [CATransaction begin];
    [CATransaction setDisableActions:YES];
    mask.frame = layer.bounds;
    mask.path = path;
    if (layer.mask == outline && outline) layer.mask = nil;
    if (mask.mask != outline) mask.mask = outline;
    layer.mask = mask;
    [CATransaction commit];
    CGPathRelease(path);
}

#endif
