"""Re-extract the saved v01 50-step Hunyuan3D 2.1 latent at another resolution."""
import os,sys,time,json,gc,argparse,hashlib
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
for key,sub in [('HF_HOME','huggingface'),('HY3DGEN_MODELS','hy3d-models'),('TORCH_HOME','torch-cache')]:os.environ[key]=str(ROOT/'.tools'/sub)
os.environ['HF_HUB_DISABLE_TELEMETRY']='1'
sys.path.insert(0,str(ROOT/'.tools/Hunyuan3D-2.1/hy3dshape'))

def main():
    ap=argparse.ArgumentParser();ap.add_argument('--version',default='v01');ap.add_argument('--steps',type=int,default=50);ap.add_argument('--resolution',type=int,default=512);args=ap.parse_args()
    if args.steps!=50 or args.resolution<1:ap.error('saved v01 latent has exactly 50 steps; resolution must be positive')
    import torch,yaml,psutil
    from PIL import Image
    from accelerate import init_empty_weights,cpu_offload,cpu_offload_with_hook
    from hy3dshape.pipelines import Hunyuan3DDiTFlowMatchingPipeline,instantiate_from_config
    out=ROOT/'subjects/lizardfolk-local-hunyuan'
    target=out/f'lizardfolk-female_geometry_21_{args.version}.glb'
    if target.exists():raise FileExistsError(target)
    weights=ROOT/'.tools/hy3d-models/tencent/Hunyuan3D-2.1/hunyuan3d-dit-v2-1'
    started=time.perf_counter();print('Memory-mapped checkpoint loading',flush=True)
    config=yaml.safe_load((weights/'config.yaml').read_text())
    ckpt=torch.load(weights/'model.fp16.ckpt',map_location='cpu',weights_only=True,mmap=True)
    print('Checkpoint groups:',list(ckpt),flush=True)
    modules={}
    for name in ['model','vae','conditioner']:
        with init_empty_weights():module=instantiate_from_config(config[name])
        result=module.load_state_dict(ckpt[name],strict=False,assign=True)
        if result.unexpected_keys:print(name,'unexpected:',result.unexpected_keys,flush=True)
        if result.missing_keys:
            allowed=name=='vae' and all(k.startswith(('encoder.','pre_kl.')) for k in result.missing_keys)
            if not allowed:raise RuntimeError((name,result.missing_keys))
            # Inference never calls the VAE encoder. Materialize only missing
            # unused parameters so normal device transfer remains possible.
            for key in result.missing_keys:
                parent,attr=key.rsplit('.',1);owner=module.get_submodule(parent);value=getattr(owner,attr)
                if isinstance(value,torch.nn.Parameter):setattr(owner,attr,torch.nn.Parameter(torch.zeros(value.shape,dtype=torch.float16),requires_grad=False))
        module.eval().requires_grad_(False);module.to(dtype=torch.float16)
        modules[name]=module
        print(name,'parameters',sum(p.numel() for p in module.parameters()),'remaining meta',sum(p.is_meta for p in module.parameters()),flush=True)
    del ckpt;gc.collect()
    pipe=Hunyuan3DDiTFlowMatchingPipeline(**modules,scheduler=instantiate_from_config(config['scheduler']),image_processor=instantiate_from_config(config['image_processor']),device='cpu',dtype=torch.float16)
    pipe.device=torch.device('cuda')
    loaded=time.perf_counter();torch.cuda.reset_peak_memory_stats()
    image_path=ROOT/'subjects/lizardfolk-female/lizardfolk-female_cutout_v01.png'
    print('Re-extracting saved v01 50-step latent at requested resolution',flush=True)
    with torch.inference_mode():
        latents=torch.load(out/'latent_21_v01.pt',map_location='cpu',weights_only=True)
        sampled=time.perf_counter()
        del modules['model'];del modules['conditioner'];pipe.model=None;pipe.conditioner=None;gc.collect();torch.cuda.empty_cache()
        pipe.vae.to('cuda');latents=latents.to('cuda')
        mesh=pipe._export(latents,output_type='trimesh',octree_resolution=args.resolution,num_chunks=4000,mc_algo='mc')[0]
    torch.cuda.synchronize();finished=time.perf_counter();mesh.export(target)
    report=dict(model='tencent/Hunyuan3D-2.1',subfolder='hunyuan3d-dit-v2-1',gpu=torch.cuda.get_device_name(),steps=args.steps,seed=42,guidance_scale=5.0,resolution=args.resolution,load_seconds=loaded-started,source_latent="latent_21_v01.pt",extraction_seconds=finished-loaded,peak_allocated_GiB=torch.cuda.max_memory_allocated()/2**30,vertices=len(mesh.vertices),faces=len(mesh.faces),output=str(target),offload='saved 50-step latent; VAE GPU extraction only',input_sha256=hashlib.sha256(image_path.read_bytes()).hexdigest())
    (out/f'benchmark_21_{args.version}.json').write_text(json.dumps(report,indent=2));print(json.dumps(report,indent=2),flush=True)

if __name__=='__main__':main()
