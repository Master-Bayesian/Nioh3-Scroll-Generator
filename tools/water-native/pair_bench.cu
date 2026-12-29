// Compare four implementations of the same regularized pair-kernel system.
// The held-out labels are deliberately zero in the sole input file.
// Standalone audit, not a Studio dependency.
#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <cstdint>
#include <fstream>
#include <iomanip>
#include <iostream>
#include <map>
#include <numeric>
#include <sstream>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>
#include <immintrin.h>
#include <cublas_v2.h>
#include <cuda_runtime.h>

namespace {
constexpr int D=13, width=256, group_size=16, max_steps=4000;
constexpr double ridge=0.01, tolerance=1.e-10;
constexpr double unit=1./((D-1)*(1.+1.5*D));
using Vec=std::vector<double>;
using Key=std::array<int,D>;
using Clock=std::chrono::steady_clock;
struct Data { std::vector<Key> train,test; Vec b; double mean; };

double elapsed(Clock::time_point t) {
    return std::chrono::duration<double,std::milli>(Clock::now()-t).count();
}
void ensure(bool ok,const std::string& msg) {
    if(!ok) throw std::runtime_error(msg);
}
void cu(cudaError_t status) {
    if(status!=cudaSuccess) throw std::runtime_error(cudaGetErrorString(status));
}
void blas(cublasStatus_t status) {
    ensure(status==CUBLAS_STATUS_SUCCESS,"cuBLAS error "+std::to_string(int(status)));
}
Data load(const char* path) {
    std::ifstream f(path);
    ensure(bool(f),"CSV not found");
    std::string s;
    Data data{};
    while(std::getline(f,s)){
        std::replace(s.begin(),s.end(),',',' ');
        std::istringstream input(s);
        int fold=-1,label=-1;
        input>>fold;
        ensure(fold>=0&&fold<=4,"fold");
        Key key{};
        for(auto& c:key)ensure(bool(input>>c)&&c>=0&&c<65536,"feature");
        ensure(bool(input>>label)&&label>=0,"label");
        if(fold==4){
            ensure(label==0,"held-out labels must be masked");
            data.test.push_back(key);
        } else {
            ensure(label>0,"training labels");
            data.train.push_back(key);data.b.push_back(label);
        }
    }
    ensure(data.train.size()==3092&&data.test.size()==1349,"unexpected roster");
    data.mean=std::accumulate(data.b.begin(),data.b.end(),0.)/data.b.size();
    for(auto& e:data.b)e-=data.mean;
    return data;
}
double kernel(const Key& a,const Key& b){
    int m=0;for(int j=0;j<D;++j)m+=a[j]==b[j];
    return (1.+m+0.5*m*(m-1)/(D-1))/(1.+1.5*D);
}
struct Dense {
    int n;
    Vec a;
    explicit Dense(const std::vector<Key>& k):n(int(k.size())),a(size_t(n)*n){
        for(int i=0;i<n;++i)for(int j=0;j<=i;++j)
            a[i*n+j]=a[j*n+i]=kernel(k[i],k[j])+(i==j?ridge:0.);
    }
    void operator()(const Vec& x,Vec& y)const{
        for(int i=0;i<n;++i){
            const double* row=a.data()+i*n;
            __m256d lo=_mm256_setzero_pd(),hi=lo;
            int j=0;
            for(;j+7<n;j+=8){
                lo=_mm256_add_pd(lo,_mm256_mul_pd(_mm256_loadu_pd(row+j),_mm256_loadu_pd(x.data()+j)));
                hi=_mm256_add_pd(hi,_mm256_mul_pd(_mm256_loadu_pd(row+j+4),_mm256_loadu_pd(x.data()+j+4)));
            }
            double acc[4];_mm256_storeu_pd(acc,_mm256_add_pd(lo,hi));
            double s=(acc[0]+acc[2])+(acc[1]+acc[3]);
            for(;j<n;++j)s+=row[j]*x[j];
            y[i]=s;
        }
    }
};
// Each feature is the indicator of a specific slot/category or a pair of
// slot/categories. Collapse features with identical TRAINING support by
// adding their integer weights. Singleton supports go on the diagonal.
// Use the original kernel for held-out prediction, where supports can differ.
struct Compact {
    int n, original=0;
    Vec diag,coeff;
    std::vector<int> starts{0},indices,rows{0},columns;
    explicit Compact(const std::vector<Key>& k):n(int(k.size())),diag(n,ridge) {
        using Id=std::array<int,4>;
        std::map<Id,std::vector<int>> ids;
        for(int i=0;i<n;++i){
            ids[{-1,0,-1,0}].push_back(i);
            for(int j=0;j<D;++j){
                ids[{j,k[i][j],-1,0}].push_back(i);
                for(int l=j+1;l<D;++l)ids[{j,k[i][j],l,k[i][l]}].push_back(i);
            }
        }
        original=int(ids.size());
        std::map<std::vector<int>,int> merged;
        for(const auto& p:ids)merged[p.second]+=p.first[2]<0?D-1:1;
        std::vector<std::vector<int>> byrow(n);
        for(const auto& p:merged){
            const auto& support=p.first;
            if(support.size()==1){diag[support[0]]+=p.second*unit;continue;}
            for(int i:support){indices.push_back(i);byrow[i].push_back(int(coeff.size()));}
            starts.push_back(int(indices.size()));
            coeff.push_back(p.second*unit);
        }
        for(const auto& row:byrow){
            columns.insert(columns.end(),row.begin(),row.end());rows.push_back(int(columns.size()));
        }
    }
    void operator()(const Vec& x,Vec& y)const{
        for(int i=0;i<n;++i)y[i]=diag[i]*x[i];
        for(int j=0;j<int(coeff.size());++j){
            double a=0.;
            for(int t=starts[j];t<starts[j+1];++t)a+=x[indices[t]];
            a*=coeff[j];
            for(int t=starts[j];t<starts[j+1];++t)y[indices[t]]+=a;
        }
    }
};
struct Result {Vec x;int steps;double ms;};
double dot(const Vec& x,const Vec& y){
    return std::inner_product(x.begin(),x.end(),y.begin(),0.);
}
template<class Apply> Result cpu(const Apply& op,const Vec& b){
    const auto start=Clock::now();
    int n=int(b.size()),steps=0;
    Vec x(n,0.),p(b),r(b),q(n);
    double s=dot(b,b),stop=s*tolerance*tolerance;
    while(s>stop&&steps<max_steps){
        op(p,q);
        const double pq=dot(p,q);
        ensure(pq>0.,"not positive definite");
        const double step=s/pq;
        for(int i=0;i<n;++i){x[i]+=step*p[i];r[i]-=step*q[i];}
        const double next=dot(r,r);
        for(int i=0;i<n;++i)p[i]=r[i]+(next/s)*p[i];
        s=next;++steps;
    }
    ensure(steps<max_steps&&std::isfinite(s),"CPU iteration failure");
    return {std::move(x),steps,elapsed(start)};
}

template<class T> struct Device {
    T* p=nullptr;
    explicit Device(size_t count){cu(cudaMalloc(&p,sizeof(T)*count));}
    explicit Device(const std::vector<T>& host):Device(host.size()){
        cu(cudaMemcpy(p,host.data(),host.size()*sizeof(T),cudaMemcpyHostToDevice));
    }
    ~Device(){if(p)cudaFree(p);}
    Device(const Device&)=delete;
    Device& operator=(const Device&)=delete;
};
__device__ double warp_sum(double x) {
    for(int d=16;d>0;d>>=1)x+=__shfl_down_sync(0xffffffffu,x,d);
    return x;
}
__device__ double block_sum(double x,double* partial) {
    const int lane=threadIdx.x%32,warp=threadIdx.x/32;
    x=warp_sum(x);
    if(lane==0)partial[warp]=x;
    __syncthreads();
    if(warp==0) {
        double s=lane<width/32?partial[lane]:0.;
        s=warp_sum(s);
        if(!lane)partial[0]=s;
    }
    __syncthreads();
    const double out=partial[0];
    __syncthreads();
    return out;
}
__global__ void gather(int n,const int* starts,const int* ids,const double* v,
                       const double* scale,const double* diag,const double* x,double* y) {
    const int lane=threadIdx.x%32,group=(blockDim.x*blockIdx.x+threadIdx.x)/32;
    if(group>=n)return;
    double a=0.;
    for(int j=starts[group]+lane;j<starts[group+1];j+=32)a+=v[ids[j]];
    a=warp_sum(a);
    if(!lane)y[group]=scale?a*scale[group]:a+diag[group]*x[group];
}
struct State {double sq,stop;int steps,done;};
__global__ void update(int n,State* st,double* p,const double* q,double* x,double* r) {
    __shared__ double partial[width/32];
    __shared__ State before;
    if(!threadIdx.x)before=*st;
    __syncthreads();
    if(before.done)return;
    double pq=0.;
    for(int j=threadIdx.x;j<n;j+=width)pq+=p[j]*q[j];
    const double denom=block_sum(pq,partial);
    if(!(denom>0.)){if(!threadIdx.x)st->done=-1;return;}
    const double step=before.sq/denom;
    double rr=0.;
    for(int j=threadIdx.x;j<n;j+=width){
        x[j]+=step*p[j];r[j]-=step*q[j];rr+=r[j]*r[j];
    }
    const double next=block_sum(rr,partial);
    for(int j=threadIdx.x;j<n;j+=width)p[j]=r[j]+(next/before.sq)*p[j];
    if(!threadIdx.x){st->sq=next;st->steps++;st->done=next<=before.stop?1:0;}
}
struct GpuSolver {
    int n,m;
    Device<double> matrix,diag,coeff,tmp;
    Device<int> starts,ids,rows,cols;
    Device<State> state;
    Device<double> x,p,q,r;
    cudaStream_t stream{};
    cublasHandle_t handle{};
    cudaGraphExec_t graph[2]{};
    GpuSolver(const Dense& d,const Compact& c):n(d.n),m(int(c.coeff.size())),
         matrix(d.a),diag(c.diag),coeff(c.coeff),tmp(m),starts(c.starts),ids(c.indices),
         rows(c.rows),cols(c.columns),state(1),x(n),p(n),q(n),r(n){
        cu(cudaStreamCreateWithFlags(&stream,cudaStreamNonBlocking));
        blas(cublasCreate(&handle));
        blas(cublasSetStream(handle,stream));
        cu(cudaMemsetAsync(p.p,0,n*sizeof(double),stream));
        for(int op=0;op<2;++op){
            mat(op);
            cu(cudaStreamSynchronize(stream));
            cudaGraph_t g{};
            cu(cudaStreamBeginCapture(stream,cudaStreamCaptureModeThreadLocal));
            for(int it=0;it<group_size;++it) {
                mat(op);
                update<<<1,width,0,stream>>>(n,state.p,p.p,q.p,x.p,r.p);
            }
            cu(cudaStreamEndCapture(stream,&g));
            cu(cudaGraphInstantiate(&graph[op],g,0));
            cu(cudaGraphDestroy(g));
        }
    }
    void mat(int compact){
        if(!compact){
            const double one=1.,zero=0.;
            // Symmetric matrix, hence identical column and row storage.
            blas(cublasDgemv(handle,CUBLAS_OP_N,n,n,&one,matrix.p,n,p.p,1,&zero,q.p,1));
        }else{
            gather<<<(m+7)/8,width,0,stream>>>(m,starts.p,ids.p,p.p,coeff.p,nullptr,nullptr,tmp.p);
            gather<<<(n+7)/8,width,0,stream>>>(n,rows.p,cols.p,tmp.p,nullptr,diag.p,p.p,q.p);
        }
    }
    Result solve(int method,const Vec& b){
        auto t=Clock::now();
        const auto bytes=n*sizeof(double);
        const double sq=dot(b,b);
        State st{sq,sq*tolerance*tolerance,0,0};
        Vec ans(n);
        cu(cudaMemcpyAsync(state.p,&st,sizeof(st),cudaMemcpyHostToDevice,stream));
        cu(cudaMemsetAsync(x.p,0,bytes,stream));
        cu(cudaMemcpyAsync(p.p,b.data(),bytes,cudaMemcpyHostToDevice,stream));
        cu(cudaMemcpyAsync(r.p,b.data(),bytes,cudaMemcpyHostToDevice,stream));
        for(int first=0;first<max_steps;first+=group_size){
            cu(cudaGraphLaunch(graph[method],stream));
            cu(cudaMemcpyAsync(&st,state.p,sizeof(st),cudaMemcpyDeviceToHost,stream));
            cu(cudaStreamSynchronize(stream));
            if(st.done)break;
        }
        ensure(st.done==1&&st.steps<max_steps&&std::isfinite(st.sq),"GPU iteration failure");
        cu(cudaMemcpyAsync(ans.data(),x.p,bytes,cudaMemcpyDeviceToHost,stream));
        cu(cudaStreamSynchronize(stream));
        return {std::move(ans),st.steps,elapsed(t)};
    }
    ~GpuSolver(){
        for(auto g:graph)cudaGraphExecDestroy(g);
        cublasDestroy(handle);cudaStreamDestroy(stream);
    }
};

double max_error(const Vec& a,const Vec& b){
    ensure(a.size()==b.size(),"size");
    double v=0.;
    for(size_t i=0;i<a.size();++i){
        ensure(std::isfinite(a[i])&&std::isfinite(b[i]),"non-finite");
        v=std::max(v,std::abs(a[i]-b[i]));
    }
    return v;
}
// Verify every entry independently by applying the compact operator to
// the standard basis. This is outside the timing interval.
double check_basis(const Dense& dense,const Compact& compact) {
    const int n=dense.n;
    Vec u(n,0.),v(n);
    double worst=0.;
    for(int i=0;i<n;++i){
        u[i]=1.;compact(u,v);u[i]=0.;
        for(int j=0;j<n;++j){
            const double err=std::abs(dense.a[i*n+j]-v[j]);
            ensure(std::isfinite(err),"basis");
            worst=std::max(worst,err);
        }
    }
    ensure(worst<=1.e-12,"compact operator mismatch");
    return worst;
}
Vec predict(const Data& data,const Vec& x){
    Vec out;
    for(const auto& key:data.test){
        double value=0.;
        for(size_t i=0;i<x.size();++i)value+=kernel(key,data.train[i])*x[i];
        out.push_back(data.mean+value);
    }
    return out;
}
double verify_residual(const Dense& d,const Vec& x,const Vec& b){
    Vec y(b.size());d(x,y);
    for(size_t j=0;j<b.size();++j)y[j]-=b[j];
    double residual=std::sqrt(dot(y,y)/dot(b,b));
    ensure(residual<1.e-7,"actual residual");
    return residual;
}
}
int main(int argc,char** argv) try {
    ensure(argc==5,"pass masked.csv timings.csv predictions.csv repeats");
    const auto data=load(argv[1]);
    std::ofstream times(argv[2]),pred(argv[3]);
    ensure(bool(times)&&bool(pred),"output");
    const int repeats=std::stoi(argv[4]);
    ensure(repeats>=1&&repeats<=21,"repeats");
    times<<"trial,method,steps,ms,residual,max_error\n"<<std::setprecision(16);
    pred<<"method,test_row,prediction\n"<<std::setprecision(17);
    auto t=Clock::now();
    Dense dense(data.train);double td=elapsed(t);
    t=Clock::now();
    Compact compact(data.train);double tc=elapsed(t);
    auto worst=check_basis(dense,compact);
    std::cout<<std::setprecision(12)<<"n="<<dense.n<<" dense_entries="<<dense.a.size()
             <<" raw_columns="<<compact.original<<" merged_nonsingleton="<<compact.coeff.size()
             <<" incidences="<<compact.indices.size()<<" basis_max_error="<<worst<<"\n"
             <<"dense_build_ms="<<td<<" compact_build_ms="<<tc<<std::endl;
    t=Clock::now();
    cu(cudaSetDevice(0));
    GpuSolver gpu(dense,compact);
    cu(cudaDeviceSynchronize());
    std::cout<<"gpu_joint_setup_ms="<<elapsed(t)<<" graph_group="<<group_size<<std::endl;
    Vec reference;
    std::array<Vec,4> known;
    const char* names[]{"cpu_dense","cpu_compact","cuda_dense","cuda_compact"};
    for(int trial=-1;trial<repeats;++trial){
        for(int j=0;j<4;++j){
            const int method=trial<0?j:(trial+j)%4;
            auto res=method==0?cpu(dense,data.b):method==1?cpu(compact,data.b):gpu.solve(method-2,data.b);
            const double rel=verify_residual(dense,res.x,data.b);
            const Vec held=predict(data,res.x);
            if(reference.empty())reference=held;
            const double err=max_error(reference,held);
            ensure(err<.001,"prediction discrepancy");
            if(trial==-1) {
                known[method]=held;
                for(size_t i=0;i<held.size();++i)pred<<names[method]<<","<<i<<","<<held[i]<<"\n";
            } else ensure(max_error(known[method],held)<.001,"repeat mismatch");
            times<<trial<<","<<names[method]<<","<<res.steps<<","<<res.ms<<","<<rel<<","<<err<<std::endl;
            std::cout<<trial<<" "<<names[method]<<" iterations="<<res.steps<<" ms="<<res.ms<<" residual="<<rel<<" max_error="<<err<<std::endl;
        }
    }
    return 0;
} catch(const std::exception& e) {
    std::cerr<<e.what()<<"\n";return 1;
}
