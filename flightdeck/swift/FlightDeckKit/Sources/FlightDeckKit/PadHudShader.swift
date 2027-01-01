extension PadHudPainter {
    static let source = """
    #include <metal_stdlib>
    using namespace metal;
    struct Item {
        float4 transform, bounds, color, parameters;
        uint kind, clip, first, count;
    };
    struct Varying {
        float4 position [[position]];
        uint index [[flat]];
    };
    float2 toLocal(float2 pixel, device const Item& item) {
        float2 d = pixel - item.transform.xy;
        float2 u = item.transform.zw;
        return float2(dot(d,u), dot(d,float2(-u.y,u.x)));
    }
    vertex Varying hudVertex(uint vertexID [[vertex_id]], uint i [[instance_id]],
                             device const Item *items [[buffer(0)]], constant float2& size [[buffer(1)]]) {
        device const Item& item = items[i];
        if (item.kind == 0) return {float4(0,0,0,1), i};
        float2 corner = float2(vertexID & 1u, vertexID >> 1u);
        float2 p = mix(item.bounds.xy - 1.0f, item.bounds.zw + 1.0f, corner);
        float2 u = item.transform.zw;
        float2 screen = item.transform.xy + p.x*u + p.y*float2(-u.y,u.x);
        return {float4(screen / size * float2(2,-2) + float2(-1,1),0,1), i};
    }
    bool inBox(float2 p, float4 b) {
        return all(p >= b.xy) && all(p < b.zw);
    }
    bool polygon(float2 p, device const float2 *vertices, uint count) {
        int winding = 0;
        float2 a = vertices[count-1];
        for (uint n=0; n<count; ++n) {
            float2 b = vertices[n];
            float side = (b.x-a.x)*(p.y-a.y) - (b.y-a.y)*(p.x-a.x);
            if (a.y <= p.y && b.y > p.y && side > 0) ++winding;
            if (a.y > p.y && b.y <= p.y && side < 0) --winding;
            a = b;
        }
        return winding != 0;
    }
    bool covers(float2 pixel, device const Item& item, device const Item *items,
                device const float2 *points, texture2d<float> atlas) {
        float2 p = toLocal(pixel,item);
        if (!inBox(p,item.bounds)) return false;
        for (uint k=item.clip; k != 0; k=items[k-1].clip) {
            device const Item& clip = items[k-1];
            if (!inBox(toLocal(pixel,clip),clip.bounds)) return false;
        }
        float4 v = item.parameters;
        switch (item.kind) {
            case 1: return true;
            case 2: {
                float radius = length(p);
                if (radius < v.x || radius > v.y) return false;
                if (v.w >= 6.283185f) return true;
                float angle = atan2(p.y,p.x) - v.z;
                return angle - floor(angle / 6.2831853f)*6.2831853f <= v.w;
            }
            case 3: {
                constexpr sampler s(coord::normalized, address::clamp_to_zero, filter::nearest);
                float2 uv = (p - item.bounds.xy)/(item.bounds.zw-item.bounds.xy);
                return atlas.sample(s,mix(v.xy,v.zw,uv),level(0.0f)).r > 0.5f;
            }
            case 4: return polygon(p,points+item.first,item.count);
            default: return false;
        }
    }
    fragment float4 hudFragment(Varying in [[stage_in]], device const Item *items [[buffer(0)]],
                                device const float2 *points [[buffer(1)]], texture2d<float> atlas [[texture(0)]]) {
        device const Item& item = items[in.index];
        float coverage = 0;
        // Integrate the binary glyph grid and sharp clips in pixel space. Bilinear
        // texture filtering would blur the interior of a large bitmap glyph.
        for (int y=0; y<4; ++y) for (int x=0; x<4; ++x) {
            float2 p = in.position.xy + (float2(x,y) - 1.5f)*0.25f;
            if (covers(p,item,items,points,atlas)) coverage += 0.0625f;
        }
        return float4(item.color.rgb,item.color.a*coverage);
    }
    """
}
