"""Experimental BPT continuation with clamped position embeddings; preserves v01 prefix."""
import os,sys,json,time,gc,hashlib,enum,collections
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
sys.path[:0]=[str(ROOT/'.tools/bpt-deps'),str(ROOT/'.tools/bpt')]
os.environ['HF_HOME']=str(ROOT/'.tools/huggingface')
os.chdir(ROOT/'.tools/bpt')
import torch,numpy as np,trimesh,yaml
from accelerate import init_empty_weights
class LossScaler: pass
class fragment_address: pass
class ZeroStageEnum(enum.IntEnum):
    disabled=0;optimizer_states=1;gradients=2;weights=3;max_stage=3
torch.serialization.add_safe_globals([(LossScaler,'deepspeed.runtime.fp16.loss_scaler.LossScaler'),(fragment_address,'deepspeed.utils.tensor_fragment.fragment_address'),(ZeroStageEnum,'deepspeed.runtime.zero.config.ZeroStageEnum')])
out=ROOT/'subjects/lizardfolk-local-hunyuan'
target=out/'lizardfolk-128-bpt_v02.glb'
if target.exists():raise FileExistsError(target)
print('Reading BPT checkpoint',flush=True)
pkg=torch.load(ROOT/'.tools/bpt-weights/bpt-8-16-500m.pt',map_location='cpu',weights_only=True,mmap=True)
print('Checkpoint keys',list(pkg),flush=True)
state=pkg.get('model',pkg.get('module'))
assert state is not None
print('State tensors',len(state),'million parameters',sum(t.numel() for t in state.values())/1e6,flush=True)
from model.model import MeshTransformer
from model.serializaiton import BPT_deserialize
from model.data_utils import to_mesh
from utils import joint_filter
c=yaml.safe_load(Path('config/BPT-open-8k-8-16.yaml').read_text())
with init_empty_weights():
    model=MeshTransformer(dim=c['dim'],attn_depth=c['depth'],max_seq_len=c['max_seq_len'],dropout=c['dropout'],mode=c['mode'],num_discrete_coors=2**c['quant_bit'],block_size=c['block_size'],offset_size=c['offset_size'],conditioned_on_pc=c['conditioned_on_pc'],use_special_block=c['use_special_block'],encoder_name=c['encoder_name'],encoder_freeze=c['encoder_freeze'])
print(model.load_state_dict(state,strict=True,assign=True),flush=True)
del pkg,state;gc.collect()
model.eval().requires_grad_(False).half()
original=json.loads((out/'bpt-benchmark_v01.json').read_text())
source=Path(original['source'])
assert hashlib.sha256(source.read_bytes()).hexdigest()==original['source_sha256']
center=np.array(original['normalization_center']);factor=original['normalization_factor']
prompt=torch.load(out/'bpt-codes_v01.pt',weights_only=True,map_location='cpu')
assert prompt.shape==(1,10000) and (prompt>=0).all()
old=model.abs_pos_emb.weight.detach()
new=torch.cat([old,old[-1:].expand(10000,-1)],dim=0).clone()
model.abs_pos_emb=torch.nn.Embedding.from_pretrained(new,freeze=True)
model.max_seq_len=20000
assert torch.equal(model.abs_pos_emb.weight[:10000],old)
del old,new;gc.collect()
torch.manual_seed(42);torch.cuda.manual_seed_all(42)
started=time.perf_counter();torch.cuda.reset_peak_memory_stats()
with torch.inference_mode():
    embeds=torch.load(out/'bpt-conditioning_v01.pt',weights_only=True,map_location='cpu').cuda()
    for name,child in model.named_children():
        if name!='conditioner':child.cuda()
    for name,param in model.named_parameters(recurse=False):param.data=param.data.cuda()
    print('Continuing 10000 saved tokens to at most 20000; clamp final learned position',flush=True)
    codes=model.generate(prompt=prompt.cuda(),temperature=0.5,cond_embeds=embeds,filter_logits_fn=joint_filter,filter_kwargs=dict(k=50,p=0.95),return_codes=True,max_seq_len=20000)
    torch.save(codes.cpu(),out/'bpt-codes_v02.pt')
    assert torch.equal(codes[:,:10000].cpu(),prompt)
    code=codes[0];ended=bool((code==model.pad_id).any());code=code[code!=model.pad_id].cpu().numpy()
    vertices=BPT_deserialize(code,block_size=model.block_size,offset_size=model.offset_size,use_special_block=model.use_special_block)
    result=to_mesh(vertices,np.arange(len(vertices)).reshape(-1,3)+1,transpose=False,post_process=True)
    result.apply_scale(1/factor);result.apply_translation(center)
    result.export(target)
report=dict(original,output=str(target),vertices=len(result.vertices),triangles=len(result.faces),tokens=len(code),ended_with_eos=ended,generation_seconds=time.perf_counter()-started,peak_allocated_GiB=torch.cuda.max_memory_allocated()/2**30,max_tokens=20000,position_extension='Preserve positions 0..9999; clamp all extra positions to learned position 9999',prefix_tokens=10000,prefix_preserved=True,continuation_seed=42,rng_note='Original RNG state was not saved; continuation reseeded to 42')
(out/'bpt-benchmark_v02.json').write_text(json.dumps(report,indent=2));print(json.dumps(report,indent=2),flush=True)
