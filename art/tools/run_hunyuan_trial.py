"""Local geometry-only image-to-3D benchmark; no cloud API or texture generation."""
import os
from pathlib import Path
import sys
import time
import json
import argparse

ROOT = Path(__file__).resolve().parents[1]
os.environ['HF_HOME'] = str(ROOT / '.tools/huggingface')
os.environ['HY3DGEN_MODELS'] = str(ROOT / '.tools/hy3d-models')
os.environ['TORCH_HOME'] = str(ROOT / '.tools/torch-cache')
os.environ['HF_HUB_DISABLE_TELEMETRY'] = '1'
os.environ['HF_HUB_DISABLE_SYMLINKS_WARNING'] = '1'
sys.path.insert(0, str(ROOT / '.tools/Hunyuan3D-2'))

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--resolution', type=int, default=256)
    parser.add_argument('--steps', type=int, default=5)
    parser.add_argument('--seed', type=int, default=42)
    parser.add_argument('--version', default='v01')
    parser.add_argument('--model', choices=['mini', 'full'], default='mini')
    args = parser.parse_args()
    import torch
    from PIL import Image
    from hy3dgen.shapegen import Hunyuan3DDiTFlowMatchingPipeline
    from huggingface_hub import snapshot_download
    out = ROOT / 'subjects/lizardfolk-local-hunyuan'
    out.mkdir(exist_ok=True)
    tag = 'full_' if args.model == 'full' else ''
    target = out / f'lizardfolk-female_geometry_{tag}{args.version}.glb'
    if target.exists():
        raise FileExistsError(target)
    print('GPU:', torch.cuda.get_device_name(), flush=True)
    started = time.perf_counter()
    model_id = 'tencent/Hunyuan3D-2' if args.model == 'full' else 'tencent/Hunyuan3D-2mini'
    subfolder = 'hunyuan3d-dit-v2-0' if args.model == 'full' else 'hunyuan3d-dit-v2-mini-turbo'
    model_dir = ROOT / '.tools/hy3d-models' / model_id
    if not (model_dir / subfolder / 'model.fp16.safetensors').exists():
        snapshot_download(model_id,
            allow_patterns=[f'{subfolder}/config.yaml',
                            f'{subfolder}/model.fp16.safetensors'],
            local_dir=model_dir)
    pipe = Hunyuan3DDiTFlowMatchingPipeline.from_pretrained(
        model_id, subfolder=subfolder,
        use_safetensors=True, device='cpu')
    # Upstream exposes offloading methods but omits DiffusionPipeline.components.
    # Supply its three actual modules without modifying the vendor checkout.
    pipe.components = {name: getattr(pipe, name) for name in ('conditioner', 'model', 'vae')}
    pipe.enable_model_cpu_offload()
    pipe.device = torch.device('cuda')
    loaded = time.perf_counter()
    torch.cuda.reset_peak_memory_stats()
    image = Image.open(ROOT / 'subjects/lizardfolk-female/lizardfolk-female_cutout_v01.png')
    print('Generating geometry...', flush=True)
    mesh = pipe(image=image, num_inference_steps=args.steps, guidance_scale=5.0,
                octree_resolution=args.resolution, num_chunks=4000,
                generator=torch.Generator(device='cuda').manual_seed(args.seed))[0]
    torch.cuda.synchronize()
    finished = time.perf_counter()
    mesh.export(target)
    report = dict(model=model_id, subfolder=subfolder,
                  gpu=torch.cuda.get_device_name(), steps=args.steps, seed=args.seed,
                  resolution=args.resolution, load_seconds=loaded-started,
                  generation_seconds=finished-loaded,
                  peak_allocated_GiB=torch.cuda.max_memory_allocated()/2**30,
                  vertices=len(mesh.vertices), faces=len(mesh.faces), output=str(target))
    (out / f'benchmark_{tag}{args.version}.json').write_text(json.dumps(report, indent=2))
    print(json.dumps(report, indent=2), flush=True)

if __name__ == '__main__':
    main()
