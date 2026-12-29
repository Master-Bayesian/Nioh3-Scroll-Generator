// Offline, fixed-work comparison. This executable is never loaded by Studio.
// Every result must match the f32 factor and f64 balance of the deployed Rust math.
#include <algorithm>
#include <chrono>
#include <cstdint>
#include <cstring>
#include <fstream>
#include <iostream>
#include <iomanip>
#include <sstream>
#include <stdexcept>
#include <string>
#include <vector>
#include <cuda_runtime.h>

using u64 = std::uint64_t;
using Clock = std::chrono::steady_clock;
struct Raw { u64 a[8]; };
struct Score { double balance; float cost; unsigned bonus; };
struct Bits { u64 balance; unsigned cost; };
static_assert(sizeof(Raw)==64 && sizeof(Score)==16);

__host__ __device__ inline float part(u64 x) {
    return float(double(x)/1000.0);
}
__host__ __device__ inline Score score(const Raw& x) {
    float y = 1.f - (part(x.a[1])+part(x.a[2]));
    y *= 1.f-part(x.a[3]);
    y *= 1.f-part(x.a[4]);
    y *= 1.f+part(x.a[5]);
    y *= 1.f-part(x.a[6]);
    y *= 1.f-part(x.a[7]);
    y = y<.1f ? .1f : y;
    return {(1000.+double(x.a[0]))/double(y),y,unsigned(x.a[0])};
}
__global__ void batch(const Raw* input, Score* result, unsigned n) {
    auto i=blockIdx.x*blockDim.x+threadIdx.x;
    if (i<n) result[i]=score(input[i]);
}

void check(cudaError_t e) {
    if(e!=cudaSuccess) throw std::runtime_error(cudaGetErrorString(e));
}
double us(Clock::time_point before){
    return std::chrono::duration<double,std::micro>(Clock::now()-before).count();
}
void validate(const std::vector<Bits>& expected, const Score* results, const Raw* input){
    for(size_t i=0;i<expected.size();++i){
        if(std::memcmp(&results[i].cost,&expected[i].cost,4)!=0 ||
           std::memcmp(&results[i].balance,&expected[i].balance,8)!=0 ||
           results[i].bonus!=input[i].a[0])
            throw std::runtime_error("bit mismatch at "+std::to_string(i));
    }
}

int main(int argc,char** argv) try {
    if(argc!=3)throw std::runtime_error("pass scored.csv timings.csv");
    std::ifstream file(argv[1]);
    std::ofstream out(argv[2]);
    if(!file||!out) throw std::runtime_error("files");
    std::vector<Raw> data;
    std::vector<Bits> expected;
    std::string line;
    while(std::getline(file,line)){
        std::replace(line.begin(),line.end(),',',' ');
        std::istringstream s(line);
        Raw x{};
        Bits b{};
        for(auto& v:x.a) if(!(s>>v)||v>1000000)throw std::runtime_error("raw");
        if(!(s>>b.cost>>b.balance))throw std::runtime_error("reference");
        data.push_back(x);expected.push_back(b);
    }
    if(data.empty()||data.size()>1000000)throw std::runtime_error("size");
    auto n=unsigned(data.size());
    auto start=Clock::now();
    check(cudaSetDevice(0));
    cudaDeviceProp prop{};
    check(cudaGetDeviceProperties(&prop,0));
    cudaStream_t stream;
    cudaEvent_t begin, end;
    check(cudaStreamCreateWithFlags(&stream,cudaStreamNonBlocking));
    check(cudaEventCreate(&begin));
    check(cudaEventCreate(&end));
    Raw *in=nullptr,*di=nullptr;
    Score *back=nullptr,*result=nullptr,*dp=nullptr;
    const auto ib=sizeof(Raw)*n,ob=sizeof(Score)*n;
    check(cudaMallocHost(&in,ib));check(cudaMallocHost(&back,ob));
    check(cudaMallocHost(&result,ob));check(cudaMalloc(&di,ib));check(cudaMalloc(&dp,ob));
    std::memcpy(in,data.data(),ib);
    auto setup=us(start);
    std::cout<<std::setprecision(9)<<"device="<<prop.name<<" rows="<<n<<" input_bytes="<<ib<<" output_bytes="<<ob<<" setup_us="<<setup<<"\n";
    auto cpu=[&](){
        auto t=Clock::now();
        for(unsigned i=0;i<n;++i)result[i]=score(in[i]);
        return us(t);
    };
    auto gpu=[&](){
        auto t=Clock::now();
        check(cudaMemcpyAsync(di,in,ib,cudaMemcpyHostToDevice,stream));
        batch<<<(n+255)/256,256,0,stream>>>(di,dp,n);
        check(cudaGetLastError());
        check(cudaMemcpyAsync(back,dp,ob,cudaMemcpyDeviceToHost,stream));
        check(cudaStreamSynchronize(stream));
        return us(t);
    };
    auto device=[&](){
        check(cudaEventRecord(begin,stream));
        batch<<<(n+255)/256,256,0,stream>>>(di,dp,n);
        check(cudaGetLastError());
        check(cudaEventRecord(end,stream));
        check(cudaEventSynchronize(end));
        float ms=0;
        check(cudaEventElapsedTime(&ms,begin,end));
        return 1000.*ms;
    };
    out<<"iteration,cpu_us,cuda_round_trip_us,cuda_resident_us\n"<<std::setprecision(12);
    for(int i=-3;i<51;++i){
        double cpu_us,gpu_us;
        if(i%2==0){cpu_us=cpu();gpu_us=gpu();}
        else{gpu_us=gpu();cpu_us=cpu();}
        validate(expected,result,in);validate(expected,back,in);
        const auto resident_us=device();
        if(i==-3)std::cout<<"first_trip_us="<<gpu_us<<"\n";
        if(i>=0)out<<i<<","<<cpu_us<<","<<gpu_us<<","<<resident_us<<"\n";
    }
    check(cudaMemcpy(back,dp,ob,cudaMemcpyDeviceToHost));
    validate(expected,back,in);
    check(cudaEventDestroy(begin));check(cudaEventDestroy(end));check(cudaStreamDestroy(stream));
    check(cudaFree(dp));check(cudaFree(di));
    check(cudaFreeHost(in));check(cudaFreeHost(back));check(cudaFreeHost(result));
    std::cout<<"checks=identical samples=51 warmups=3\n";
    return 0;
} catch(const std::exception& e){std::cerr<<e.what()<<"\n";return 1;}
